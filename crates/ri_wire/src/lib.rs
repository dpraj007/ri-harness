//! Wire formats: server-sent events, HTTP/1.1 responses, chunked transfer decoding, URLs. Pure logic.
//!
//! Written in the subset of Rust that both rustc and Rattle's Rust dialect accept.
//! The rules are in docs/research/rattle-dialect-guide.md, section 7.
//!
//! Nothing here opens a socket or a file. The transport feeds bytes in as they arrive and gets out
//! whatever is complete, so every decoder is incremental and every input may be split anywhere.
//! All input is treated as untrusted: parsers return [`Error`] instead of panicking, and every buffer
//! has a size limit.

mod ascii;
pub mod checks;
pub mod error;
pub mod http;
pub mod sse;
pub mod url;

pub use error::Error;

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
