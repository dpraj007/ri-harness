//! Every text the edit tool gives the model. The model reads these, so they match Pi byte for byte.
//!
//! Strings copied from Pi (packages/coding-agent/src/core/tools/edit.ts and edit-diff.ts),
//! MIT licence, Copyright (c) 2026 Earendil Inc.

/// From `validateEditInput`: `edits` is missing, not a list, or empty.
pub const INVALID_INPUT: &str =
    "Edit tool input is invalid. edits must contain at least one replacement.";

/// From `widenReplacementsToLines`: fuzzy normalisation changed the number of lines (for example a
/// last line of only whitespace with no line feed after it).
pub const LINE_COUNT_MISMATCH: &str =
    "Cannot preserve unchanged lines because the base content has a different line count.";

/// From `getReplacementLineRange`: a match that lies on no line (only an empty file can cause it).
pub const RANGE_OUTSIDE: &str = "Replacement range is outside the base content.";

/// `Successfully replaced N block(s) in PATH.`, where N is the number of edits.
pub fn success_message(path: &str, replaced: usize) -> String {
    format!("Successfully replaced {replaced} block(s) in {path}.")
}

pub fn not_found(path: &str, edit_index: usize, total_edits: usize) -> String {
    if total_edits == 1 {
        return format!(
            "Could not find the exact text in {path}. The old text must match exactly including all whitespace and newlines."
        );
    }
    format!(
        "Could not find edits[{edit_index}] in {path}. The oldText must match exactly including all whitespace and newlines."
    )
}

pub fn duplicate(path: &str, edit_index: usize, total_edits: usize, occurrences: usize) -> String {
    if total_edits == 1 {
        return format!(
            "Found {occurrences} occurrences of the text in {path}. The text must be unique. Please provide more context to make it unique."
        );
    }
    format!(
        "Found {occurrences} occurrences of edits[{edit_index}] in {path}. Each oldText must be unique. Please provide more context to make it unique."
    )
}

pub fn empty_old_text(path: &str, edit_index: usize, total_edits: usize) -> String {
    if total_edits == 1 {
        return format!("oldText must not be empty in {path}.");
    }
    format!("edits[{edit_index}].oldText must not be empty in {path}.")
}

pub fn no_change(path: &str, total_edits: usize) -> String {
    if total_edits == 1 {
        return format!(
            "No changes made to {path}. The replacement produced identical content. This might indicate an issue with special characters or the text not existing as expected."
        );
    }
    format!("No changes made to {path}. The replacements produced identical content.")
}

/// `first` is the edit that starts earlier in the file, `second` the one it runs into.
pub fn overlap(path: &str, first: usize, second: usize) -> String {
    format!(
        "edits[{first}] and edits[{second}] overlap in {path}. Merge them into one edit or target disjoint regions."
    )
}
