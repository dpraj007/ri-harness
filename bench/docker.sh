#!/usr/bin/env bash
# Run the benchmark locally inside the development container (bench/Dockerfile): build the
# image, build ri with cargo and the pinned toolchain, then run bench/run.sh. The container has
# no network, so neither harness can reach a real API. Numbers from this are for development
# only; see bench/README.md.
#
#   bench/docker.sh                       # results in bench/results/latest/
#   BENCH_RUNS=10 bench/docker.sh         # BENCH_* and RI_RATTLE_BIN are passed through
#
# RI_RATTLE_BIN, if set, must be a path inside the container, e.g. under /work (the repository).
set -euo pipefail

HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$HERE/.." && pwd)
IMAGE=${BENCH_IMAGE:-ri-bench:dev}
RUST_TOOLCHAIN=$(sed -n 's/^channel = "\(.*\)"/\1/p' "$ROOT/rust-toolchain.toml")

# Docker on Windows (Git Bash) needs Windows-style host paths and no MSYS path mangling.
host_path() {
  if command -v cygpath >/dev/null 2>&1; then cygpath -w "$1"; else printf '%s' "$1"; fi
}
export MSYS_NO_PATHCONV=1

docker build --quiet --build-arg "RUST_TOOLCHAIN=$RUST_TOOLCHAIN" -t "$IMAGE" "$(host_path "$HERE")" >/dev/null

ENV_ARGS=()
for name in BENCH_RUNS BENCH_ROUNDS BENCH_WARMUP BENCH_TIME_RUNS BENCH_WORKLOADS BENCH_HARNESSES BENCH_SEED \
            RI_RATTLE_BIN; do
  [[ -n ${!name:-} ]] && ENV_ARGS+=(-e "$name=${!name}")
done
# BENCH_OUT, if given, is relative to the repository (mounted at /work).
ENV_ARGS+=(-e "BENCH_OUT=/work/${BENCH_OUT:-bench/results/latest}")

# Cargo's output and registry live in named volumes, so the timed work never touches the
# (possibly slow) bind mount and rebuilds are incremental.
docker run --rm --network none \
  -v "$(host_path "$ROOT"):/work" -w /work \
  -v ri-cargo-target:/tmp/target -e CARGO_TARGET_DIR=/tmp/target \
  -v ri-cargo-registry:/usr/local/cargo/registry \
  ${ENV_ARGS[@]+"${ENV_ARGS[@]}"} \
  "$IMAGE" bash -c 'set -euo pipefail
    cargo build --release --offline -p ri
    RI_BIN=/tmp/target/release/ri bash bench/run.sh'
