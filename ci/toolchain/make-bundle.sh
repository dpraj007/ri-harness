#!/usr/bin/env bash
# Assembles the toolchain bundle: the compiler, the compiled standard library and the licence files.
# With the bundle, a later job can compile Rattle programs without bootstrapping or Bazel.
#
# Usage: RATTLE_SRC=/path/to/rattle-src make-bundle.sh OUTPUT_DIR
# Expects the bootstrap to be finished (rattle/build/rattle) and the standard library built with
#   bazel build --output_groups=code //library/{core,os,access,heap,global,alloc,std}
set -euo pipefail

out=${1:?usage: make-bundle.sh OUTPUT_DIR}
src=${RATTLE_SRC:?RATTLE_SRC must point at the Rattle checkout}
rattle=$src/rattle
crates="core os access heap global alloc std"

mkdir -p "$out/library" "$out/licenses"
install -m 755 "$rattle/build/rattle" "$out/rattle"

for crate in $crates; do
  mkdir -p "$out/library/$crate"
  for extension in rti rtc rtb rtg rto rts baseline.rto; do
    # .rts is a symlink to the object that `rattle build` links, so follow links.
    cp -L "$rattle/bazel-bin/library/$crate/$crate.$extension" "$out/library/$crate/"
  done
done

# Licence and notice files, keeping their paths so each one stays next to the name of what it covers.
(
  cd "$src"
  for file in LICENSE NOTICE rattle/LICENSE rattle/NOTICE antt/LICENSE antt/NOTICE.md \
    rattle/bootstrap/LICENSE-MUSL rattle/bootstrap/LICENSE-LIBUNWIND rattle/bootstrap/notices.md; do
    [ -f "$file" ] && install -D -m 644 "$file" "$out/licenses/$file"
  done
  find rattle/library -path '*third_party*' \( -iname 'LICENSE*' -o -iname 'NOTICE*' -o -iname 'COPYING*' \) -type f |
    while IFS= read -r file; do install -D -m 644 "$file" "$out/licenses/$file"; done
)

cp "$src/RATTLE_COMMIT" "$out/RATTLE_COMMIT"
{
  echo "Rattle toolchain bundle"
  echo "Source: https://github.com/anthropics/rattle at commit $(cat "$src/RATTLE_COMMIT")"
  echo "Contents: rattle (the compiler), library/ (compiled standard library), licenses/"
  echo "Built by the workflows in https://github.com/dpraj007/ri-harness"
} > "$out/README.txt"

du -sh "$out"
find "$out" -maxdepth 3 -type f | sort | head -80
