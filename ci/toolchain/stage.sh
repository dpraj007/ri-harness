#!/bin/bash
# Runs one stage of the Rattle bootstrap.
#
# This follows rattle/bootstrap.sh at the pinned commit step for step, split into stages so that a CI
# job can stop after any of them and a later job can carry on from a checkpoint of the build folder.
# Stage 1 resumes inside itself (its driver skips steps whose output exists). Stages 2 to 5 start from
# an empty stage folder each time they run.
#
# Usage: RATTLE_DIR=/path/to/rattle-src/rattle stage.sh <0..6>

set -euo pipefail

stage=${1:?usage: stage.sh <0..6>}
cd "${RATTLE_DIR:?RATTLE_DIR must point at the rattle/ folder of the Rattle checkout}"

# shellcheck disable=SC1091
source bootstrap/steps.sh

# antt trusts its cache, so every stage has to use the same one as bootstrap.sh does.
export ANTT_CACHE_DIR=$PWD/build/stage1/antt-cache
mkdir -p build/stage1

fresh() {
  rm -rf "build/stage$1"
  mkdir -p "build/stage$1"
}

case $stage in
  0)
    build_antt
    generate_sources
    bootstrap/mounts/generate.sh
    ;;
  1)
    compile_with_antt build/stage1/bootstrap
    ;;
  2)
    fresh 2
    compile_with_prover build/stage1/bootstrap build/stage2
    build_image
    link build/stage1/bootstrap build/stage2 rattle --image "$image"
    ;;
  3)
    fresh 3
    optimize build/stage2/rattle build/stage3
    link build/stage2/rattle build/stage3 rattle --image "$image"
    ;;
  4 | 5)
    previous=$((stage - 1))
    fresh "$stage"
    optimize "build/stage$previous/rattle" "build/stage$stage" -O3 --profile compiler/cli/rattle/profile.txt
    link "build/stage$previous/rattle" "build/stage$stage" rattle --image "$image"
    ;;
  6)
    diff --recursive --brief build/stage4 build/stage5
    install build/stage5/rattle build/rattle
    echo "Stages 4 and 5 are equal. The compiler is build/rattle."
    sha256sum build/rattle
    ;;
  *)
    echo "error: unknown stage $stage" >&2
    exit 2
    ;;
esac
