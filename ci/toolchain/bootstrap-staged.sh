#!/bin/bash
# Runs as many bootstrap stages as fit in a time budget, and records which ones finished.
#
# A stage that finishes leaves build/markers/stageN.done, so the next run skips it. When the budget runs
# out the current stage is stopped and the script exits 0 with status "partial"; the caller saves the
# build folder and a later job continues from it.
#
# Environment:
#   RATTLE_DIR       the rattle/ folder of the Rattle checkout (required)
#   BUDGET_MINUTES   how long this run may take in total (default 285)
#   GITHUB_OUTPUT    if set, "status=done|partial|failed" is appended to it

set -uo pipefail

: "${RATTLE_DIR:?RATTLE_DIR must point at the rattle/ folder of the Rattle checkout}"
budget_minutes=${BUDGET_MINUTES:-285}
here=$(dirname "$(realpath "$0")")
markers=$RATTLE_DIR/build/markers
deadline=$(($(date +%s) + budget_minutes * 60))
last_stage=6

# A stage that cannot resume is not started unless this many seconds are left.
minimum_for() {
  case $1 in
    2 | 3 | 4 | 5) echo 3600 ;;
    *) echo 300 ;;
  esac
}

mkdir -p "$markers"

heartbeat() {
  local began=$1 stage=$2
  while sleep 300; do
    printf '[heartbeat] stage %s, %d min in, load %s, available memory %s MiB, swap used %s MiB, build folder %s\n' \
      "$stage" $((($(date +%s) - began) / 60)) \
      "$(cut -d' ' -f1 /proc/loadavg)" \
      "$(awk '/^MemAvailable/ { print int($2 / 1024) }' /proc/meminfo)" \
      "$(awk '/^SwapTotal/ { total = $2 } /^SwapFree/ { free = $2 } END { print int((total - free) / 1024) }' /proc/meminfo)" \
      "$(du -sh "$RATTLE_DIR/build" 2> /dev/null | cut -f1)"
    if [ "$stage" = 1 ]; then
      printf '[heartbeat] stage 1 steps finished so far: %s\n' \
        "$(find "$RATTLE_DIR/build/stage1/bootstrap.work/src" -name '*.antt' 2> /dev/null | wc -l)"
    else
      printf '[heartbeat] stage %s files written so far: %s\n' "$stage" \
        "$(find "$RATTLE_DIR/build/stage$stage" -type f 2> /dev/null | wc -l)"
    fi
  done
}

status=partial
for stage in $(seq 0 $last_stage); do
  if [ -e "$markers/stage$stage.done" ]; then
    echo "Stage $stage: done in an earlier run"
    continue
  fi

  remaining=$((deadline - $(date +%s)))
  if ((remaining < $(minimum_for "$stage"))); then
    echo "Stage $stage: not started, only $((remaining / 60)) min of the budget are left"
    break
  fi

  echo "::group::Stage $stage"
  began=$(date +%s)
  heartbeat "$began" "$stage" &
  heartbeat_pid=$!
  timeout --kill-after=60 "${remaining}s" bash "$here/stage.sh" "$stage"
  code=$?
  kill "$heartbeat_pid" 2> /dev/null
  wait "$heartbeat_pid" 2> /dev/null
  echo "::endgroup::"

  took=$(($(date +%s) - began))
  echo "stage $stage: exit $code after $((took / 60)) min $((took % 60)) s" | tee -a "$markers/timings.txt"

  if ((code == 0)); then
    touch "$markers/stage$stage.done"
  elif ((code == 124 || code == 137)); then
    echo "Stage $stage: stopped at the end of the time budget"
    break
  else
    echo "::error::Stage $stage failed with exit code $code"
    status=failed
    break
  fi
done

[ -e "$markers/stage$last_stage.done" ] && status=done

echo "Bootstrap status: $status"
echo "Timings so far:"
cat "$markers/timings.txt" 2> /dev/null
[ -z "${GITHUB_OUTPUT:-}" ] || echo "status=$status" >> "$GITHUB_OUTPUT"
[ "$status" != failed ]
