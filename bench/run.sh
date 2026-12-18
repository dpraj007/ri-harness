#!/usr/bin/env bash
# Benchmark harness overhead: the real Pi versus Ri (built by cargo and, optionally, by Rattle)
# doing identical work against the same scripted fake Anthropic server, so the model's speed is
# not a factor. See bench/README.md for what is measured and the fairness rules.
#
#   bench/run.sh
#
# Environment (all optional):
#   PI_BIN            Pi CLI (default: pi on PATH)
#   RI_BIN            Ri built by cargo (default: ri on PATH)
#   RI_RATTLE_BIN     Ri built by Rattle; benchmarked only if set and the file exists
#   BENCH_RUNS        timed runs per harness and workload (default 30)
#   BENCH_ROUNDS      the runs are split into this many rounds, with the harness order shuffled
#                     in each round (default 5)
#   BENCH_WARMUP      warm-up runs per harness in each round (default 2)
#   BENCH_TIME_RUNS   GNU time runs per harness and workload, interleaved (default 10)
#   BENCH_WORKLOADS   subset of: startup plain-answer one-tool loop-20 (default: all)
#   BENCH_HARNESSES   subset of: pi ri-rustc ri-rattle (default: every available one)
#   BENCH_OUT         results directory (default bench/results/latest)
#   BENCH_SEED        seed for the harness order (default: random, recorded in the results)
#   BENCH_TMP         where the run directories live; must not be a slow or network mount
#                     (default /tmp)
set -euo pipefail

HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$HERE/.." && pwd)
FAUX="$ROOT/tests/faux"
LIB="$HERE/lib"

BENCH_RUNS=${BENCH_RUNS:-30}
BENCH_ROUNDS=${BENCH_ROUNDS:-5}
BENCH_WARMUP=${BENCH_WARMUP:-2}
BENCH_TIME_RUNS=${BENCH_TIME_RUNS:-10}
BENCH_WORKLOADS=${BENCH_WORKLOADS:-startup plain-answer one-tool loop-20}
BENCH_HARNESSES=${BENCH_HARNESSES:-}
BENCH_OUT=${BENCH_OUT:-$HERE/results/latest}
BENCH_SEED=${BENCH_SEED:-$(( (RANDOM << 15) | RANDOM ))}
BENCH_TMP=${BENCH_TMP:-/tmp}
VALIDATE_TIMEOUT_S=120

# What tests/faux/run-pi.sh and run-ri.sh pass; the Pi recordings were made with these.
MODEL_ID=claude-faux-1
MAX_TOKENS=32000
BASE_PATH=/usr/local/bin:/usr/bin:/bin

die() { printf 'bench: %s\n' "$*" >&2; exit 1; }
note() { printf 'bench: %s\n' "$*" >&2; }

# ---- inputs and tools -------------------------------------------------------------------------

for name in BENCH_RUNS BENCH_ROUNDS BENCH_TIME_RUNS BENCH_SEED; do
  [[ ${!name} =~ ^[1-9][0-9]*$ ]] || die "$name must be a positive integer, got '${!name}'"
done
[[ $BENCH_WARMUP =~ ^[0-9]+$ ]] || die "BENCH_WARMUP must be a non-negative integer, got '$BENCH_WARMUP'"
((BENCH_ROUNDS <= BENCH_RUNS)) || die "BENCH_ROUNDS ($BENCH_ROUNDS) must not exceed BENCH_RUNS ($BENCH_RUNS)"
# Each round does the same number of runs, so the total is BENCH_RUNS rounded up to a multiple.
PER_ROUND=$(( (BENCH_RUNS + BENCH_ROUNDS - 1) / BENCH_ROUNDS ))

command -v python3 >/dev/null || die "python3 is required"
command -v hyperfine >/dev/null || die "hyperfine 2.x is required (see bench/README.md)"
HYPERFINE_VERSION=$(hyperfine --version | awk '{print $2}')
[[ ${HYPERFINE_VERSION%%.*} -ge 2 ]] 2>/dev/null \
  || die "hyperfine 2.x is required (its JSON export changed in 2.0); found $HYPERFINE_VERSION"
if [[ ! -x /usr/bin/time ]] || ! grep -q 'GNU' <<<"$(/usr/bin/time --version 2>&1)"; then
  die "GNU time is required at /usr/bin/time (Debian and Ubuntu package: time)"
fi
env -i -C / true 2>/dev/null || die "env -C is required (GNU coreutils 8.28 or later)"

declare -A BIN=()
AVAILABLE=()
if PI_PATH=$(command -v -- "${PI_BIN:-pi}"); then
  BIN[pi]=$PI_PATH
  AVAILABLE+=(pi)
else
  note "Pi not found (PI_BIN=${PI_BIN:-pi})"
fi
if RI_PATH=$(command -v -- "${RI_BIN:-ri}"); then
  BIN[ri-rustc]=$(realpath -- "$RI_PATH")
  AVAILABLE+=(ri-rustc)
else
  note "Ri not found (RI_BIN=${RI_BIN:-ri})"
fi
if [[ -n ${RI_RATTLE_BIN:-} ]]; then
  if [[ -f $RI_RATTLE_BIN && -x $RI_RATTLE_BIN ]]; then
    BIN[ri-rattle]=$(realpath -- "$RI_RATTLE_BIN")
    AVAILABLE+=(ri-rattle)
  else
    note "RI_RATTLE_BIN is set but $RI_RATTLE_BIN is not an executable file: skipping ri-rattle"
  fi
fi

HARNESSES=()
if [[ -n $BENCH_HARNESSES ]]; then
  for h in $BENCH_HARNESSES; do
    [[ -n ${BIN[$h]:-} ]] || die "harness '$h' was requested but is not available"
    HARNESSES+=("$h")
  done
else
  [[ -n ${BIN[pi]:-} && -n ${BIN[ri-rustc]:-} ]] \
    || die "both pi and ri-rustc are needed for a comparison (set PI_BIN and RI_BIN, or BENCH_HARNESSES)"
  HARNESSES=("${AVAILABLE[@]}")
fi

WORKLOADS=()
for w in $BENCH_WORKLOADS; do
  case $w in
    startup|plain-answer|one-tool|loop-20) WORKLOADS+=("$w") ;;
    *) die "unknown workload '$w' (startup, plain-answer, one-tool, loop-20)" ;;
  esac
done
((${#WORKLOADS[@]} > 0)) || die "no workloads selected"

# Pi's CLI starts with "#!/usr/bin/env node", so node must be on the harness PATH. When node is
# not in one of the standard directories (e.g. actions/setup-node), its directory goes first.
HARNESS_PATH=$BASE_PATH
if [[ " ${HARNESSES[*]} " == *" pi "* ]]; then
  NODE_PATH_BIN=$(command -v node) || die "node is required to run Pi"
  node_dir=$(dirname -- "$NODE_PATH_BIN")
  case ":$BASE_PATH:" in
    *":$node_dir:"*) ;;
    *) HARNESS_PATH="$node_dir:$BASE_PATH" ;;
  esac
fi

# The results directory is replaced at the end; refuse to clobber something that is not ours.
if [[ -e $BENCH_OUT ]]; then
  [[ -d $BENCH_OUT ]] || die "BENCH_OUT ($BENCH_OUT) exists and is not a directory"
  if [[ -n $(ls -A -- "$BENCH_OUT") && ! -f $BENCH_OUT/.ri-bench ]]; then
    die "BENCH_OUT ($BENCH_OUT) is not empty and was not written by this script"
  fi
fi

SCR=$(mktemp -d "$BENCH_TMP/ri-bench.XXXXXXXX")
RAW="$SCR/out/raw"
mkdir -p "$RAW/hyperfine" "$RAW/time" "$RAW/validation"
SERVER_PIDS=()

# Each Ri build runs from a copy in one local directory, so where a build happens to live (a cache
# volume, a download directory) cannot make one of them start faster. BIN keeps the originals for
# the footprint.
declare -A RUN_BIN=()
for h in "${HARNESSES[@]}"; do
  if [[ $h == pi ]]; then
    RUN_BIN[$h]=${BIN[$h]}
  else
    mkdir -p "$SCR/bin/$h"
    cp -- "${BIN[$h]}" "$SCR/bin/$h/ri"
    RUN_BIN[$h]="$SCR/bin/$h/ri"
  fi
done

cleanup() {
  local pid
  for pid in ${SERVER_PIDS[@]+"${SERVER_PIDS[@]}"}; do
    kill "$pid" 2>/dev/null || true
    wait "$pid" 2>/dev/null || true
  done
  rm -rf "$SCR"
}
trap cleanup EXIT

# ---- helpers ----------------------------------------------------------------------------------

# start_server SCENARIO ERRFILE [server options...]: starts tests/faux/server.py on a free port
# and sets SERVER_PID and SERVER_PORT.
start_server() {
  local scenario=$1 errfile=$2
  shift 2
  python3 "$FAUX/server.py" --port 0 --scenario "$scenario" "$@" 2>"$errfile" &
  SERVER_PID=$!
  SERVER_PIDS+=("$SERVER_PID")
  SERVER_PORT=""
  for _ in $(seq 1 200); do
    SERVER_PORT=$(sed -n 's/^listening on [^:]*:\([0-9]*\)$/\1/p' "$errfile")
    [[ -n $SERVER_PORT ]] && return 0
    sleep 0.05
  done
  cat "$errfile" >&2
  die "the faux server did not start"
}

stop_server() {
  kill "$1" 2>/dev/null || true
  wait "$1" 2>/dev/null || true
}

# build_cmd HARNESS WORKLOAD RUN_DIR PORT PROMPT: sets CMD to the exact command line of one run.
# Environment and flags are those of tests/faux/run-pi.sh and run-ri.sh: env -i with only these
# variables, the working directory set with env -C (run-*.sh use cd in a subshell), and the same
# flags. The timeout wrapper of run-*.sh is left out of timed runs; validation runs keep it.
build_cmd() {
  local harness=$1 workload=$2 dir=$3 port=$4 prompt=$5
  CMD=(env -i -C "$dir/work" PATH="$HARNESS_PATH" HOME="$dir/home" LANG=C.UTF-8 TZ=UTC)
  case $harness in
    pi)
      CMD+=(PI_CODING_AGENT_DIR="$dir/agent" PI_OFFLINE=1 ANTHROPIC_API_KEY=faux-dummy-key "${RUN_BIN[pi]}")
      if [[ $workload == startup ]]; then
        CMD+=(--version)
      else
        CMD+=(-p --no-session -nc --no-mcp --no-extensions --no-skills --no-prompt-templates --no-themes
              --no-approve --offline --model "anthropic/$MODEL_ID" --thinking off -- "$prompt")
      fi
      ;;
    *)
      CMD+=(ANTHROPIC_API_KEY=faux-dummy-key "${RUN_BIN[$harness]}")
      if [[ $workload == startup ]]; then
        CMD+=(--version)
      else
        CMD+=(-p --no-session -nc --base-url "http://127.0.0.1:$port"
              --model "$MODEL_ID" --max-tokens "$MAX_TOKENS" --thinking off -- "$prompt")
      fi
      ;;
  esac
}

# Quote an argument list as one string for hyperfine, which splits it with POSIX shell-word rules
# and runs it without a shell (-N).
quote_cmd() {
  local out="" arg
  for arg in "$@"; do out+="'${arg//\'/\'\\\'\'}' "; done
  printf '%s' "${out% }"
}

# Prove that hyperfine splits the quoted CMD back into exactly the argument list that validation
# runs, by letting it run a program that prints its arguments.
check_argv() {
  local dump='import json, sys; print(json.dumps(sys.argv[1:]))' want got
  want=$(python3 -c "$dump" "${CMD[@]}")
  rm -f "$SCR/argv.json"
  hyperfine -N --runs 1 --style none --output "$SCR/argv.json" \
    "$(quote_cmd python3 -c "$dump" "${CMD[@]}")" >/dev/null 2>&1 \
    || die "hyperfine could not run the argument check"
  got=$(cat "$SCR/argv.json")
  [[ $want == "$got" ]] || die "hyperfine splits the command differently: wanted $want, got $got"
}

# make_template HARNESS WORKLOAD DEST PORT: the run directory every run of that pair starts from.
make_template() {
  local harness=$1 workload=$2 dest=$3 port=$4 scenario="-" models=()
  [[ $workload == startup ]] || scenario="$FAUX/scenarios/$workload.json"
  [[ $harness == pi && $workload != startup ]] && models=(--models-port "$port")
  python3 "$LIB/workdir.py" template "$scenario" "$dest" ${models[@]+"${models[@]}"}
}

# Shuffle HARNESSES into ORDER (Fisher-Yates driven by the seeded $RANDOM).
shuffle_harnesses() {
  ORDER=("${HARNESSES[@]}")
  local i j tmp
  for ((i = ${#ORDER[@]} - 1; i > 0; i--)); do
    j=$((RANDOM % (i + 1)))
    tmp=${ORDER[i]}; ORDER[i]=${ORDER[j]}; ORDER[j]=$tmp
  done
}

server_counts() { python3 "$LIB/stats.py" "$1"; }

# check_counts HARNESS WORKLOAD PHASE PORT BEFORE_JSON RUNS EXPECTED_PER_RUN
# The server must have seen exactly RUNS conversations of EXPECTED_PER_RUN requests each, and
# never have run out of script, so a harness that stops early cannot look fast.
check_counts() {
  local harness=$1 workload=$2 phase=$3 port=$4 before=$5 runs=$6 per_run=$7 after
  after=$(server_counts "$port")
  python3 - "$before" "$after" "$runs" "$per_run" "$harness" "$workload" "$phase" "$RAW/checks.tsv" <<'PY' \
    || die "request-count check failed for $harness on $workload ($phase); see above. No results were written."
import json, sys
before, after = json.loads(sys.argv[1]), json.loads(sys.argv[2])
runs, per_run = int(sys.argv[3]), int(sys.argv[4])
harness, workload, phase, dest = sys.argv[5:9]
delta = {key: after[key] - before[key] for key in ("requests", "message_requests", "conversations", "exhausted")}
expected = {"requests": runs * per_run, "message_requests": runs * per_run, "conversations": runs, "exhausted": 0}
ok = delta == expected
with open(dest, "a", encoding="utf-8") as handle:
    handle.write("\t".join([workload, harness, phase, str(runs), str(expected["message_requests"]),
                            str(delta["message_requests"]), str(delta["conversations"]),
                            str(delta["exhausted"]), "pass" if ok else "FAIL"]) + "\n")
if not ok:
    sys.stderr.write(f"bench: {harness} {workload} {phase}: expected {expected}, the server saw {delta}\n")
sys.exit(0 if ok else 1)
PY
}

# ---- validation -------------------------------------------------------------------------------

# validate HARNESS WORKLOAD: one run of the exact timed command against a logging faux server
# (default mode, as in tests/faux), checked with tests/faux/check.py. Aborts on failure.
validate() {
  local harness=$1 workload=$2
  local vdir="$RAW/validation/$workload-$harness" run="$SCR/validate-$harness-$workload"
  local port=0 pid="" code prompt="" scenario="$FAUX/scenarios/$workload.json"
  mkdir -p "$vdir"
  if [[ $workload != startup ]]; then
    prompt=$(python3 "$LIB/workdir.py" field "$scenario" prompt)
    start_server "$scenario" "$vdir/server.err" --log "$vdir/requests.jsonl"
    pid=$SERVER_PID port=$SERVER_PORT
  fi
  make_template "$harness" "$workload" "$run" "$port"
  build_cmd "$harness" "$workload" "$run" "$port" "$prompt"
  check_argv
  set +e
  timeout "$VALIDATE_TIMEOUT_S" "${CMD[@]}" </dev/null >"$vdir/stdout.txt" 2>"$vdir/stderr.txt"
  code=$?
  set -e
  printf '%s\n' "$code" >"$vdir/exit_code.txt"
  [[ -n $pid ]] && stop_server "$pid"
  python3 "$LIB/workdir.py" snapshot "$run/work" "$vdir/workdir_after.json"
  rm -rf "$run"

  local ok=1
  if [[ $workload == startup ]]; then
    [[ $code -eq 0 && -s $vdir/stdout.txt ]] || ok=0
    printf 'exit_code=%s stdout=%q\n' "$code" "$(head -c 200 "$vdir/stdout.txt")" >"$vdir/check.txt"
  else
    python3 "$FAUX/check.py" "$scenario" "$vdir" >"$vdir/check.txt" 2>&1 || ok=0
  fi
  if ((!ok)); then
    cat "$vdir/check.txt" >&2
    echo "--- stderr of the run (first 40 lines) ---" >&2
    head -n 40 "$vdir/stderr.txt" >&2
    die "validation failed for $harness on $workload: not benchmarking a run that does not do the work"
  fi
  printf '%s\t%s\tpass\t%s\n' "$workload" "$harness" "$code" >>"$RAW/validation.tsv"
}

# ---- one workload -----------------------------------------------------------------------------

bench_workload() {
  local workload=$1
  local scenario="$FAUX/scenarios/$workload.json" prompt="" per_run=0 harness
  declare -A port=() pid=() before=()
  if [[ $workload != startup ]]; then
    prompt=$(python3 "$LIB/workdir.py" field "$scenario" prompt)
    per_run=$(python3 "$LIB/workdir.py" field "$scenario" requests)
  fi
  printf '%s\t%s\n' "$workload" "$per_run" >>"$RAW/workloads.tsv"

  note "$workload: validating ${HARNESSES[*]}"
  for harness in "${HARNESSES[@]}"; do validate "$harness" "$workload"; done

  # One repeat-mode server per harness, without a request log, so each harness's request count
  # can be checked on its own.
  for harness in "${HARNESSES[@]}"; do
    port[$harness]=0
    if [[ $workload != startup ]]; then
      start_server "$scenario" "$SCR/server-$harness-$workload.err" --repeat
      pid[$harness]=$SERVER_PID port[$harness]=$SERVER_PORT
      before[$harness]=$(server_counts "$SERVER_PORT")
    fi
    make_template "$harness" "$workload" "$SCR/tmpl-$harness-$workload" "${port[$harness]}"
  done

  # Wall clock: hyperfine, in rounds; within a round hyperfine runs the commands one after the
  # other, so the order is shuffled every round.
  local round args
  for ((round = 1; round <= BENCH_ROUNDS; round++)); do
    shuffle_harnesses
    printf '%s\thyperfine-%s\t%s\n' "$workload" "$round" "${ORDER[*]}" >>"$RAW/orders.tsv"
    args=()
    for harness in "${ORDER[@]}"; do
      build_cmd "$harness" "$workload" "$SCR/run-$harness-$workload" "${port[$harness]}" "$prompt"
      args+=(-n "$harness"
             --prepare "bash '$LIB/reset.sh' '$SCR/tmpl-$harness-$workload' '$SCR/run-$harness-$workload'"
             "$(quote_cmd "${CMD[@]}")")
    done
    note "$workload: hyperfine round $round/$BENCH_ROUNDS (${ORDER[*]})"
    hyperfine -N --style basic --input null --output null \
      --metrics time_wall_clock,time_user,time_system,memory_peak_resident \
      --warmup "$BENCH_WARMUP" --runs "$PER_ROUND" \
      --export-json "$RAW/hyperfine/$workload-r$round.json" \
      "${args[@]}" >"$SCR/hyperfine-$workload-r$round.log" 2>&1 \
      || { cat "$SCR/hyperfine-$workload-r$round.log" >&2; die "hyperfine failed on $workload (a run exited non-zero?)"; }
  done
  if [[ $workload != startup ]]; then
    for harness in "${HARNESSES[@]}"; do
      check_counts "$harness" "$workload" hyperfine "${port[$harness]}" "${before[$harness]}" \
        $((BENCH_ROUNDS * (BENCH_WARMUP + PER_ROUND))) "$per_run"
      before[$harness]=$(server_counts "${port[$harness]}")
    done
  fi

  # Peak memory and CPU time: GNU time, harnesses interleaved run by run in shuffled order.
  local i code tdir="$RAW/time/$workload"
  mkdir -p "$tdir"
  note "$workload: GNU time, $BENCH_TIME_RUNS runs per harness"
  for ((i = 1; i <= BENCH_TIME_RUNS; i++)); do
    shuffle_harnesses
    printf '%s\ttime-%s\t%s\n' "$workload" "$i" "${ORDER[*]}" >>"$RAW/orders.tsv"
    for harness in "${ORDER[@]}"; do
      bash "$LIB/reset.sh" "$SCR/tmpl-$harness-$workload" "$SCR/run-$harness-$workload"
      build_cmd "$harness" "$workload" "$SCR/run-$harness-$workload" "${port[$harness]}" "$prompt"
      set +e
      /usr/bin/time -v -o "$tdir/$harness-$i.txt" "${CMD[@]}" </dev/null >/dev/null 2>"$SCR/time-stderr.txt"
      code=$?
      set -e
      if ((code != 0)); then
        head -n 40 "$SCR/time-stderr.txt" >&2
        die "$harness exited $code on $workload under GNU time"
      fi
    done
  done
  for harness in "${HARNESSES[@]}"; do
    if [[ $workload != startup ]]; then
      check_counts "$harness" "$workload" time "${port[$harness]}" "${before[$harness]}" "$BENCH_TIME_RUNS" "$per_run"
      stop_server "${pid[$harness]}"
    fi
    rm -rf "$SCR/tmpl-$harness-$workload" "$SCR/run-$harness-$workload"
  done
}

# ---- main -------------------------------------------------------------------------------------

note "harnesses: ${HARNESSES[*]}; workloads: ${WORKLOADS[*]}"
note "$BENCH_ROUNDS rounds x $PER_ROUND runs (+$BENCH_WARMUP warm-up) per harness and workload; $BENCH_TIME_RUNS GNU time runs; seed $BENCH_SEED"
RANDOM=$BENCH_SEED

# Versions, from one isolated --version run each (also proves the binaries start).
VERSION_ARGS=()
for harness in "${HARNESSES[@]}"; do
  make_template "$harness" startup "$SCR/version-$harness" 0
  build_cmd "$harness" startup "$SCR/version-$harness" 0 ""
  version=$("${CMD[@]}" </dev/null 2>/dev/null | head -n 1) || die "$harness --version failed"
  rm -rf "$SCR/version-$harness"
  VERSION_ARGS+=(--harness "$harness=${BIN[$harness]}=$version")
done

python3 "$LIB/envinfo.py" --repo "$ROOT" --hyperfine "$HYPERFINE_VERSION" "${VERSION_ARGS[@]}" >"$RAW/environment.json"
FOOT_ARGS=()
for harness in "${HARNESSES[@]}"; do FOOT_ARGS+=(--harness "$harness=${BIN[$harness]}"); done
python3 "$LIB/footprint.py" --path "$HARNESS_PATH" "${FOOT_ARGS[@]}" >"$RAW/footprint.json"

for workload in "${WORKLOADS[@]}"; do bench_workload "$workload"; done

# Everything passed: publish the results directory and write the report.
python3 - "$RAW/config.json" <<PY
import json, sys
config = {
    "runs_requested": $BENCH_RUNS, "rounds": $BENCH_ROUNDS, "runs_per_round": $PER_ROUND,
    "runs": $((BENCH_ROUNDS * PER_ROUND)), "warmup_per_round": $BENCH_WARMUP,
    "time_runs": $BENCH_TIME_RUNS, "seed": $BENCH_SEED,
    "harnesses": "${HARNESSES[*]}".split(), "workloads": "${WORKLOADS[*]}".split(),
    "harness_path": "$HARNESS_PATH",
}
with open(sys.argv[1], "w", encoding="utf-8") as handle:
    json.dump(config, handle, indent=2)
    handle.write("\n")
PY
rm -rf -- "$BENCH_OUT"
mkdir -p -- "$BENCH_OUT"
cp -R "$SCR/out/." "$BENCH_OUT/"
: >"$BENCH_OUT/.ri-bench"
python3 "$LIB/report.py" "$BENCH_OUT"
note "results: $BENCH_OUT/results.md and $BENCH_OUT/results.json"
