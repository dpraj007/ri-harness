//! Values passed into and out of the edit algorithm.

/// One `{oldText, newText}` replacement as the model sent it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    pub old_text: String,
    pub new_text: String,
}

impl Edit {
    pub fn new(old_text: &str, new_text: &str) -> Edit {
        Edit {
            old_text: old_text.to_string(),
            new_text: new_text.to_string(),
        }
    }
}

/// Replacement of `match_length` bytes at `match_index` with `new_text` (Pi's `TextReplacement`).
///
/// Offsets are UTF-8 byte offsets, where Pi's are UTF-16 code unit offsets. Both always fall on
/// character boundaries, so the two describe the same ranges and sort in the same order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Replacement {
    pub match_index: usize,
    pub match_length: usize,
    pub new_text: String,
}

/// What `apply_edits_to_normalized_content` returns (Pi's `AppliedEditsResult`). The caller diffs
/// `base_content` against `new_content` for the tool's `details`, which the model does not see.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppliedEdits {
    /// The file's text without BOM and with LF line endings.
    pub base_content: String,
    /// `base_content` with the edits applied.
    pub new_content: String,
    /// Sorted, disjoint replacements of `base_content` that turn it into `new_content`.
    pub replacements: Vec<Replacement>,
}

/// A successful edit: the text to write back and what the success message reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditOutcome {
    /// The complete file text to write, BOM and original line endings included.
    pub new_content: String,
    /// Number of edits, as `success_message` reports it.
    pub replaced: usize,
    /// The LF-normalised before/after texts and replacements, for building the diff.
    pub applied: AppliedEdits,
}
