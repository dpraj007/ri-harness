//! The edit tool's text algorithm: line-ending and BOM handling, exact and fuzzy matching, uniqueness and overlap rules. Pure logic.
//!
//! Written in the subset of Rust that both rustc and Rattle's Rust dialect accept.
//! The rules are in docs/research/rattle-dialect-guide.md, section 7.
//!
//! A port of the `edit` tool of Pi (MIT licence, Copyright (c) 2026 Earendil Inc.): given a file's
//! text and a list of `{oldText, newText}` replacements, [`apply_edits`] returns the text to write
//! back or the exact error message Pi gives. There is no file I/O here.
//!
//! Positions are UTF-8 byte offsets where Pi's are UTF-16 code units. Every position falls on a
//! character boundary, so ranges and their order agree; the only number the model sees that depends
//! on string units is the occurrence count of an old text that fuzzy normalisation empties, which is
//! computed in UTF-16 units as Pi does. Fuzzy matching uses a bounded subset of NFKC, see
//! [`nfkc_subset`].

pub mod apply;
pub mod checks;
pub mod fuzzy;
pub mod line_endings;
pub mod messages;
mod nfkc_compose_table;
mod nfkc_map_table;
pub mod nfkc_subset;
pub mod prepare;
pub mod splice;
pub mod types;
mod widen;

pub use apply::{apply_edits, apply_edits_to_normalized_content};
pub use fuzzy::{count_occurrences, fuzzy_find_text, normalize_for_fuzzy_match};
pub use line_endings::{LineEnding, line_ending_at, normalize_to_lf, split_bom, strip_bom};
pub use messages::success_message;
pub use prepare::{EditsArg, prepare_and_validate, prepare_edit_arguments, validate_edit_input};
pub use splice::apply_replacements_to_original;
pub use types::{AppliedEdits, Edit, EditOutcome, Replacement};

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
