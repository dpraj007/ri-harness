//! The agent: message types, Anthropic Messages request building and stream parsing, tool-argument validation and the agent loop. Pure logic.
//!
//! Written in the subset of Rust that both rustc and Rattle's Rust dialect accept.
//! The rules are in docs/research/rattle-dialect-guide.md, section 7.
//!
//! The behaviour follows Pi 1.10.0 (MIT, Copyright (c) 2026 Earendil Inc.), checked against the
//! recordings in `tests/faux/`. Each module says where it differs from Pi and why.

pub mod agent_loop;
pub mod anthropic;
pub mod checks;
pub mod js;
pub mod print_mode;
pub mod regex;
pub mod retry;
pub mod system_prompt;
pub mod tool_specs;
pub mod types;
pub mod validation;

#[cfg(test)]
mod tests {
    use crate::checks;

    /// Runs every check of this crate. The same checks run in the Rattle build through `ri_selftest`.
    #[test]
    fn checks_pass() {
        let mut failures: Vec<String> = Vec::new();
        for name in checks::NAMES {
            match checks::run(name) {
                Some(Ok(())) => {}
                Some(Err(message)) => failures.push(format!("{name}: {message}")),
                None => failures.push(format!("{name}: listed in NAMES but not handled by run()")),
            }
        }
        assert!(
            failures.is_empty(),
            "{} check(s) failed:\n{}",
            failures.len(),
            failures.join("\n")
        );
    }
}
