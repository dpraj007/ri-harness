#!/usr/bin/env bash
# Runs every check in its own process, the way the Rattle build has to: a panic there kills the
# process, so one process per check keeps a crash from hiding the rest.
#
# Usage: ci/selftest-loop.sh path/to/ri_selftest
set -uo pipefail

binary=${1:?usage: selftest-loop.sh path/to/ri_selftest}
failed=0
total=0

while IFS= read -r name; do
  total=$((total + 1))
  output=$(timeout 300 "$binary" "$name" 2>&1)
  code=$?
  if ((code != 0)); then
    failed=$((failed + 1))
    case $code in
      124) reason="timed out" ;;
      132) reason="panicked (SIGILL)" ;;
      133) reason="out of room (SIGTRAP)" ;;
      139) reason="segmentation fault" ;;
      *) reason="exit $code" ;;
    esac
    echo "FAIL  $name: $reason"
    echo "$output" | sed 's/^/      /'
  fi
done < <("$binary" list)

echo "$total checks, $failed failed"
((total > 0 && failed == 0))
