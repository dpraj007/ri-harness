#!/usr/bin/env bash
# Compiles and runs a hello-world with nothing but a toolchain bundle. This is the check that the
# bundle works on its own.
#
# Usage: hello.sh BUNDLE_DIR
set -euo pipefail

bundle=$(realpath "${1:?usage: hello.sh BUNDLE_DIR}")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

mkdir -p "$work/hello/src" "$work/out"
printf 'fn main() {\n    println!("hello");\n}\n' > "$work/hello/src/main.rs"

libraries="core os access heap global alloc std"
library_arguments=()
for crate in $libraries; do
  library_arguments+=("$crate=$bundle/library/$crate/$crate.rti")
done

cd "$work"
"$bundle/rattle" build --unproved --crate-name hello --output out/hello \
  --library-crates core,os,access,heap,global,alloc,std \
  "${library_arguments[@]}" \
  hello=hello/src/main.rs,core,std

actual=$(out/hello)
if [ "$actual" != "hello" ]; then
  echo "error: expected 'hello', got '$actual'" >&2
  exit 1
fi
ls -l out/hello
echo "hello-world built by the bundle prints: $actual"
