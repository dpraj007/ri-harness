#!/usr/bin/env bash
# hyperfine --prepare step, outside the timed region: replace a run directory with a fresh copy
# of its template, so every timed run starts from the scenario's prepared files.
#
#   reset.sh TEMPLATE_DIR RUN_DIR
set -euo pipefail
rm -rf -- "$2"
cp -a -- "$1" "$2"
