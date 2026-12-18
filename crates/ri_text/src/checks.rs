//! Checks for this crate, written as plain functions so that both `cargo test` and the Rattle-built
//! `ri_selftest` binary can run them. Rattle has no test command, so `#[test]` alone is not enough.
//!
//! To add a check: write `fn check_x() -> Result<(), String>`, add its name to `NAMES`, and add an arm
//! to `run`.

/// The name of every check, in the order they should run.
pub const NAMES: &[&str] = &[];

/// Runs one check by name. Returns `None` if there is no check with that name.
pub fn run(name: &str) -> Option<Result<(), String>> {
    match name {
        _ => None,
    }
}
