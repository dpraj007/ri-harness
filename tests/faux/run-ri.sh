#!/usr/bin/env bash
# Run ri in print mode against the faux server for one scenario and save normalised stdout,
# stderr, exit code, request log and the final working-directory files. The counterpart of
# run-pi.sh, with the same isolation, so the two runs can be compared.
#
#   run-ri.sh SCENARIO.json OUT_DIR
#
# Environment: RI_BIN (default: ri), RI_TIMEOUT_S (default: 120).
set -euo pipefail

if [[ $# -ne 2 ]]; then
  echo "usage: $0 SCENARIO.json OUT_DIR" >&2
  exit 2
fi

SCENARIO=$(realpath "$1")
OUT=$2
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
RI_BIN=$(realpath "$(command -v "${RI_BIN:-ri}")")
RI_TIMEOUT_S=${RI_TIMEOUT_S:-120}
# The model id and output limit the Pi recordings were made with.
MODEL_ID=claude-faux-1
MAX_TOKENS=32000

mkdir -p "$OUT"
OUT=$(realpath "$OUT")

SCRATCH=$(mktemp -d /tmp/ri-faux.XXXXXXXX)
WORK="$SCRATCH/work"
FAKE_HOME="$SCRATCH/home"
RAW="$SCRATCH/raw"
mkdir -p "$WORK" "$FAKE_HOME" "$RAW"
SERVER_PID=""

cleanup() {
  if [[ -n "$SERVER_PID" ]]; then kill "$SERVER_PID" 2>/dev/null || true; wait "$SERVER_PID" 2>/dev/null || true; fi
  rm -rf "$SCRATCH"
}
trap cleanup EXIT

# Create the scenario's prepared files in the working directory.
python3 - "$SCENARIO" "$WORK" <<'PY'
import json, os, sys
scenario, work = sys.argv[1], sys.argv[2]
for rel, content in json.load(open(scenario, encoding="utf-8")).get("files", {}).items():
    path = os.path.join(work, rel)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="") as handle:
        handle.write(content)
PY
PROMPT=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1], encoding="utf-8"))["prompt"], end="")' "$SCENARIO")

python3 "$HERE/server.py" --port 0 --scenario "$SCENARIO" --log "$RAW/requests.jsonl" 2>"$RAW/server.err" &
SERVER_PID=$!
PORT=""
for _ in $(seq 1 100); do
  PORT=$(sed -n 's/^listening on [^:]*:\([0-9]*\)$/\1/p' "$RAW/server.err")
  [[ -n "$PORT" ]] && break
  sleep 0.05
done
if [[ -z "$PORT" ]]; then
  echo "faux server did not start:" >&2
  cat "$RAW/server.err" >&2
  exit 1
fi

# The same minimal environment as the Pi run. Flags:
#   --base-url     the faux server (plain http, so ri's own HTTP client is used)
#   --model, --max-tokens, --thinking off
#                  what the Pi recordings used, so the request bodies are comparable
#   -nc            no AGENTS.md / CLAUDE.md discovery
# Standard input is /dev/null: ri, like pi, would otherwise prepend piped input to the prompt.
set +e
(
  cd "$WORK"
  env -i \
    PATH="/usr/local/bin:/usr/bin:/bin" \
    HOME="$FAKE_HOME" \
    LANG=C.UTF-8 \
    TZ=UTC \
    ANTHROPIC_API_KEY=faux-dummy-key \
    timeout "$RI_TIMEOUT_S" "$RI_BIN" -p --no-session -nc \
      --base-url "http://127.0.0.1:$PORT" \
      --model "$MODEL_ID" --max-tokens "$MAX_TOKENS" --thinking off \
      -- "$PROMPT" \
      </dev/null >"$RAW/stdout.txt" 2>"$RAW/stderr.txt"
)
EXIT_CODE=$?
set -e
printf '%s\n' "$EXIT_CODE" >"$RAW/exit_code.txt"

kill "$SERVER_PID" 2>/dev/null || true
wait "$SERVER_PID" 2>/dev/null || true
SERVER_PID=""
[[ -f "$RAW/requests.jsonl" ]] || : >"$RAW/requests.jsonl"

python3 - "$WORK" "$RAW/workdir_after.json" <<'PY'
import json, os, sys
work, dest = sys.argv[1], sys.argv[2]
files = {}
for root, _dirs, names in os.walk(work):
    for name in names:
        path = os.path.join(root, name)
        with open(path, "rb") as handle:
            files[os.path.relpath(path, work)] = handle.read().decode("utf-8", errors="replace")
with open(dest, "w", encoding="utf-8", newline="\n") as handle:
    json.dump(dict(sorted(files.items())), handle, indent=2, ensure_ascii=False)
    handle.write("\n")
PY

python3 "$HERE/normalize.py" \
  --replace "$WORK=<WORKDIR>" \
  --replace "$FAKE_HOME=<HOME>" \
  --replace "$SCRATCH=<SCRATCH>" \
  --replace "127.0.0.1:$PORT=127.0.0.1:<PORT>" \
  --in-dir "$RAW" --out-dir "$OUT" \
  requests.jsonl stdout.txt stderr.txt exit_code.txt workdir_after.json

echo "$(basename "$SCENARIO" .json): exit=$EXIT_CODE requests=$(wc -l <"$OUT/requests.jsonl")" >&2
