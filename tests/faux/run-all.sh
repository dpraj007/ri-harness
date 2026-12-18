#!/usr/bin/env bash
# Rebuild the Pi goldens from scratch in one command: build the recording image, run every
# scenario with the real Pi inside a container that has no network (loopback only), and
# check each run against its scenario's expectations.
#
#   tests/faux/run-all.sh                    # all scenarios -> tests/faux/golden/pi/
#   tests/faux/run-all.sh one-tool loop-20   # only these scenarios
#   tests/faux/run-all.sh --out /tmp/again   # write elsewhere (e.g. to diff for determinism)
#
# Inside the container the script re-runs itself with --in-container.
set -euo pipefail

HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
PI_VERSION=1.10.0
IMAGE="ri-faux-pi:$PI_VERSION"
OUT="$HERE/golden/pi"
IN_CONTAINER=0
NAMES=()

while [[ $# -gt 0 ]]; do
  case "$1" in
    --out) OUT=$2; shift 2 ;;
    --in-container) IN_CONTAINER=1; shift ;;
    -h|--help) sed -n '2,11p' "${BASH_SOURCE[0]}"; exit 0 ;;
    *) NAMES+=("$1"); shift ;;
  esac
done

if [[ ${#NAMES[@]} -eq 0 ]]; then
  for path in "$HERE"/scenarios/*.json; do NAMES+=("$(basename "$path" .json)"); done
fi

if [[ $IN_CONTAINER -eq 1 ]]; then
  failures=0
  for name in "${NAMES[@]}"; do
    rm -rf "${OUT:?}/$name"
    bash "$HERE/run-pi.sh" "$HERE/scenarios/$name.json" "$OUT/$name"
    python3 "$HERE/check.py" "$HERE/scenarios/$name.json" "$OUT/$name" || failures=$((failures + 1))
  done
  echo "scenarios: ${#NAMES[@]}, failed: $failures" >&2
  [[ $failures -eq 0 ]]
  exit
fi

# Docker on Windows (Git Bash) needs Windows-style host paths and no MSYS path mangling.
host_path() {
  if command -v cygpath >/dev/null 2>&1; then cygpath -w "$1"; else printf '%s' "$1"; fi
}
export MSYS_NO_PATHCONV=1

mkdir -p "$OUT"
OUT=$(cd "$OUT" && pwd)

docker build --quiet --build-arg "PI_VERSION=$PI_VERSION" -t "$IMAGE" "$(host_path "$HERE")" >/dev/null

# On Linux hosts run as the calling user so the bind-mounted output stays writable and owned
# by them; Docker Desktop (Windows/macOS) maps ownership itself.
USER_ARGS=()
if [[ "$(uname -s)" == Linux ]]; then USER_ARGS=(--user "$(id -u):$(id -g)"); fi

docker run --rm --network none ${USER_ARGS[@]+"${USER_ARGS[@]}"} \
  -v "$(host_path "$HERE"):/faux:ro" \
  -v "$(host_path "$OUT"):/out" \
  "$IMAGE" bash /faux/run-all.sh --in-container --out /out "${NAMES[@]}"
