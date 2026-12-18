//! JSON value, strict parser and serialiser. Pure logic: no OS access, no foreign code.
//!
//! Written in the subset of Rust that both rustc and Rattle's Rust dialect accept.
//! The rules are in docs/research/rattle-dialect-guide.md, section 7.
//!
//! Used to read LLM API responses (streamed SSE `data:` payloads, tool-call arguments) and to build request
//! bodies. Parsing is strict RFC 8259; output matches JavaScript's `JSON.stringify` byte for byte.

mod error;
mod number;
mod object;
mod parser;
mod string;
mod value;
mod write;

pub mod checks;

pub use error::JsonError;
pub use parser::{MAX_DEPTH, parse, parse_str};
pub use value::Json;
pub use write::{to_string, to_string_pretty, write_escaped, write_json};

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
