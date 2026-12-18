//! Ri's command-line layer: argument parsing, context files, the HTTP transports and the print-mode run.
//!
//! Written in the subset of Rust that both rustc and Rattle's Rust dialect accept.
//! The rules are in docs/research/rattle-dialect-guide.md, section 7.

pub mod app;
pub mod args;
pub mod checks;
pub mod client;
pub mod context_files;
pub mod curl;
pub mod process;
pub mod tcp;
pub mod transport;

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
        assert!(failures.is_empty(), "{} check(s) failed:\n{}", failures.len(), failures.join("\n"));
    }
}
