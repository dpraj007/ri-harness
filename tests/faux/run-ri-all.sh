#!/usr/bin/env bash
# Run every scenario through ri and compare each run with the recording of the real Pi.
#
#   RI_BIN=path/to/ri run-ri-all.sh [OUT_DIR]
#
# Exits non-zero if any scenario differs from its recording or misses its own expectations.
set -uo pipefail

HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
OUT=${1:-$(mktemp -d /tmp/ri-runs.XXXXXXXX)}
failed=0

for scenario in "$HERE"/scenarios/*.json; do
  name=$(basename "$scenario" .json)
  # The provider-error-then-retry timing makes this the slow one; everything else is instant.
  bash "$HERE/run-ri.sh" "$scenario" "$OUT/$name" || failed=1
  python3 "$HERE/check.py" "$scenario" "$OUT/$name" | grep -v '^PASS' || true
  python3 "$HERE/check.py" "$scenario" "$OUT/$name" >/dev/null || failed=1
  python3 "$HERE/compare-ri.py" "$HERE/golden/pi/$name" "$OUT/$name" || failed=1
done

if ((failed)); then
  echo "ri differs from the Pi recordings (runs kept in $OUT)"
  exit 1
fi
echo "ri matches the Pi recordings for every scenario"
