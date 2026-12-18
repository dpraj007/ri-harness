//! Text utilities: head and tail truncation with Pi's limits, size formatting, line handling. Pure logic.
//!
//! Written in the subset of Rust that both rustc and Rattle's Rust dialect accept.
//! The rules are in docs/research/rattle-dialect-guide.md, section 7.
//!
//! The behaviour and every string the model sees are ported from Pi (MIT, Copyright (c) 2026 Earendil
//! Inc.), `packages/coding-agent/src/core/tools/`: `truncate.ts`, `read.ts`, `bash.ts` and
//! `output-accumulator.ts`.

pub mod bash_text;
pub mod checks;
mod js_text;
pub mod output_tail;
pub mod read_text;
pub mod size;
pub mod truncate;
pub mod utf8_stream;

pub use bash_text::{
    BashEnd, BashText, FullOutputFile, INVALID_TIMEOUT_ERROR, ShellExit, TIMEOUT_TOO_LARGE_ERROR,
    append_status, bash_output, bash_output_for_bytes, format_output, timeout_millis,
    working_directory_missing,
};
pub use js_text::{slice_head, slice_tail};
pub use output_tail::OutputTail;
pub use read_text::read_output;
pub use size::format_size;
pub use truncate::{
    DEFAULT_MAX_BYTES, DEFAULT_MAX_LINES, GREP_MAX_LINE_LENGTH, TruncatedBy, TruncationResult,
    count_lines, truncate_head, truncate_line, truncate_tail,
};
pub use utf8_stream::Utf8StreamDecoder;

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
