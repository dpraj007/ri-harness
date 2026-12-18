# Working on Ri

Ri's source is compiled by two compilers: `rustc` (through Cargo) for development and tests, and Rattle
for the shipped binary. Code has to be accepted by both, so it is written in a restricted subset of
Rust.

## Rules

The full rules, with the evidence for each, are in
[docs/research/rattle-dialect-guide.md](docs/research/rattle-dialect-guide.md). Section 7 is the one-page
list. Read sections 2, 3 and 7 before writing code. The ones that catch people most often:

- Edition 2024, `.rs` files only, no dependencies from crates.io, no build scripts, no proc macros.
- No `unsafe` and no `extern "C"` outside `crates/ri_os`.
- No glob imports from `std` or `core`. Import items by name.
- A panic under Rattle kills the process with SIGILL and runs no destructors. On any input that comes
  from outside (files, the network, the model), return an `Err` instead of indexing, slicing or
  unwrapping in a way that can panic. Recursive parsers carry an explicit depth limit.
- Keep generics shallow and write types where inference is subtle (closure parameters, numeric literals
  in generic calls).
- Never let output depend on `HashMap` order, and never compare `{:?}` output of std types.
- Statics and consts hold literals only. Pass state explicitly.
- Do not use `std::process::Command`, `std::env::set_var` or `io::Error::last_os_error`.

## Checks instead of tests

Rattle has no test command, so tests are plain functions that both toolchains can call.

Each crate has `src/checks.rs` (it may declare submodules under `src/checks/`) with:

```rust
pub const NAMES: &[&str] = &["parses_empty_object", /* ... */];

pub fn run(name: &str) -> Option<Result<(), String>> {
    match name {
        "parses_empty_object" => Some(check_parses_empty_object()),
        _ => None,
    }
}

fn check_parses_empty_object() -> Result<(), String> { /* ... */ }
```

A check returns `Err(message)` with enough detail to diagnose the failure (expected and actual values).
It must not panic to signal failure. `cargo test` runs every check through one `#[test]` per crate, and
the `ri_selftest` binary runs them one per process in the Rattle build.

## Before you hand work over

```sh
cargo test -p <crate>            # the crate's checks pass
cargo run -p ri_selftest -- all  # every crate's checks pass
cargo clippy -p <crate> -- -D warnings
```

`crates/ri_os` only does real work on Linux. Test it in a container:

```sh
docker run --rm -v "$PWD":/work -w /work -e CARGO_TARGET_DIR=/tmp/target rust:1-bookworm \
    cargo test -p ri_os
```

## Style

- Small files (aim for under 400 lines) and small functions, grouped by what they do.
- Strings that the model sees (tool descriptions, notices, error messages) are copied from Pi exactly and
  covered by a check. Pi's behaviour is described in [docs/research/pi-spec.md](docs/research/pi-spec.md).
- Comments say why, not what.
