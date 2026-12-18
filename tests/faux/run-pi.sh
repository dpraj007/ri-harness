#!/usr/bin/env bash
# Run the real Pi CLI in print mode against the faux server for one scenario and save
# normalised stdout, stderr, exit code, request log and the final working-directory files.
#
# Meant to run inside the recording container (see Dockerfile and run-all.sh), so that Pi's
# bash tool and paths behave as on Linux. Usage:
#
#   run-pi.sh SCENARIO.json OUT_DIR
#
# Environment overrides: PI_BIN (default: pi), PI_TIMEOUT_S (default: 120).
set -euo pipefail

if [[ $# -ne 2 ]]; then
  echo "usage: $0 SCENARIO.json OUT_DIR" >&2
  exit 2
fi

SCENARIO=$(realpath "$1")
OUT=$2
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
PI_BIN=${PI_BIN:-pi}
PI_TIMEOUT_S=${PI_TIMEOUT_S:-120}
# Fixed model id that only exists in the generated models.json, so Pi's bundled catalog
# (and its per-model compat flags) never influences the request.
MODEL_ID=claude-faux-1
MODEL_NAME="Claude Faux 1"

mkdir -p "$OUT"
OUT=$(realpath "$OUT")

# Fresh, isolated directories for every run: the cwd Pi works in, Pi's agent dir
# (settings, auth, models.json), and a HOME with nothing in it.
SCRATCH=$(mktemp -d /tmp/ri-faux.XXXXXXXX)
WORK="$SCRATCH/work"
AGENT="$SCRATCH/agent"
FAKE_HOME="$SCRATCH/home"
mkdir -p "$WORK" "$AGENT" "$FAKE_HOME"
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

# Start the faux server on a free port and wait for its "listening on host:port" line.
RAW="$SCRATCH/raw"
mkdir -p "$RAW"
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

# Point Pi's built-in "anthropic" provider at the faux server and add one model to it.
# - baseUrl: the Anthropic SDK appends /v1/messages (and ?beta=true) to it.
# - api: anthropic-messages, the wire format under test.
# - reasoning:true + --thinking off makes Pi send thinking:{type:"disabled"}, as it does for
#   real Claude models with thinking off, and keeps requests free of thinking budgets.
# - input includes "image" so the read tool description matches a real Claude model.
# The API key comes from ANTHROPIC_API_KEY (dummy value) so the ordinary env-var path is used.
cat >"$AGENT/models.json" <<JSON
{
  "providers": {
    "anthropic": {
      "baseUrl": "http://127.0.0.1:$PORT",
      "api": "anthropic-messages",
      "models": [
        {
          "id": "$MODEL_ID",
          "name": "$MODEL_NAME",
          "reasoning": true,
          "input": ["text", "image"],
          "contextWindow": 200000,
          "maxTokens": 32000,
          "cost": {"input": 0, "output": 0, "cacheRead": 0, "cacheWrite": 0}
        }
      ]
    }
  }
}
JSON

# Run Pi with a minimal, explicit environment (env -i) so nothing from the caller leaks in:
#   PI_CODING_AGENT_DIR  isolated agent dir holding only models.json
#   PI_OFFLINE=1         no startup network operations (catalog refresh, update checks)
#   ANTHROPIC_API_KEY    dummy key; the faux server only records that one was sent
#   HOME                 empty home, so no ~/.pi or ~/.agents resources are found
#   LANG/TZ              fixed locale and time zone for reproducible tool output
# Flags:
#   -p                   print mode: run the prompt, print the final text, exit
#   --no-session         do not write a session file
#   -nc                  no AGENTS.md / CLAUDE.md discovery (keeps project_context out)
#   --no-mcp, --no-extensions, --no-skills, --no-prompt-templates, --no-themes
#                        only the built-in four tools and the stock system prompt
#   --no-approve         ignore project-local .pi files in the working directory
#   --offline            same as PI_OFFLINE=1, belt and braces
#   --model anthropic/claude-faux-1 --thinking off
#                        the fixed faux model with thinking disabled
# stdin is /dev/null: print mode would otherwise prepend piped stdin to the prompt.
set +e
(
  cd "$WORK"
  env -i \
    PATH="/usr/local/bin:/usr/bin:/bin" \
    HOME="$FAKE_HOME" \
    LANG=C.UTF-8 \
    TZ=UTC \
    PI_CODING_AGENT_DIR="$AGENT" \
    PI_OFFLINE=1 \
    ANTHROPIC_API_KEY=faux-dummy-key \
    timeout "$PI_TIMEOUT_S" "$PI_BIN" -p \
      --no-session -nc --no-mcp --no-extensions --no-skills --no-prompt-templates --no-themes \
      --no-approve --offline \
      --model "anthropic/$MODEL_ID" --thinking off \
      -- "$PROMPT" \
      </dev/null >"$RAW/stdout.txt" 2>"$RAW/stderr.txt"
)
EXIT_CODE=$?
set -e
printf '%s\n' "$EXIT_CODE" >"$RAW/exit_code.txt"

kill "$SERVER_PID" 2>/dev/null || true
wait "$SERVER_PID" 2>/dev/null || true
SERVER_PID=""

# Snapshot every file left in the working directory (path -> content).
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

# Pi's install directory appears in the <docs> section of the system prompt: find the
# package root by walking up from the resolved CLI script to the nearest package.json.
PI_PACKAGE_DIR=$(dirname "$(realpath "$(command -v "$PI_BIN")")")
while [[ "$PI_PACKAGE_DIR" != / && ! -f "$PI_PACKAGE_DIR/package.json" ]]; do
  PI_PACKAGE_DIR=$(dirname "$PI_PACKAGE_DIR")
done
python3 "$HERE/normalize.py" \
  --replace "$WORK=<WORKDIR>" \
  --replace "$AGENT=<AGENT_DIR>" \
  --replace "$FAKE_HOME=<HOME>" \
  --replace "$PI_PACKAGE_DIR=<PI_PACKAGE_DIR>" \
  --replace "$SCRATCH=<SCRATCH>" \
  --replace "127.0.0.1:$PORT=127.0.0.1:<PORT>" \
  --in-dir "$RAW" --out-dir "$OUT" \
  requests.jsonl stdout.txt stderr.txt exit_code.txt workdir_after.json

echo "$(basename "$SCENARIO" .json): exit=$EXIT_CODE requests=$(wc -l <"$OUT/requests.jsonl")" >&2
