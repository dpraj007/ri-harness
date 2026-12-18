//! The edit algorithm: match every edit against the original text, check emptiness, uniqueness and
//! overlap, apply all or nothing, and splice the result back into the file's own line endings.
//!
//! Behaviour ported from Pi (packages/coding-agent/src/core/tools/edit.ts `execute` and
//! edit-diff.ts `applyEditsToNormalizedContent`), MIT licence, Copyright (c) 2026 Earendil Inc.

use std::cmp::Ordering;

use crate::fuzzy::{count_split_pieces_minus_one, find_with, normalize_for_fuzzy_match};
use crate::line_endings::{normalize_to_lf, split_bom};
use crate::messages;
use crate::splice::{apply_replacements, apply_replacements_to_original};
use crate::types::{AppliedEdits, Edit, EditOutcome, Replacement};
use crate::widen::widen_replacements_to_lines;

/// The edit tool without its file I/O. `raw_file_text` is the whole file decoded as UTF-8 (Pi decodes
/// with `Buffer.toString("utf-8")`, which turns invalid bytes into U+FFFD as
/// `String::from_utf8_lossy` does). `path` appears only in error messages, spelled as the tool shows
/// it. Returns the complete text to write back, or the error message the model sees; on error nothing
/// must be written.
///
/// An empty `edits` gives Pi's input validation error, which Pi raises before touching the file.
pub fn apply_edits(raw_file_text: &str, path: &str, edits: &[Edit]) -> Result<EditOutcome, String> {
    if edits.is_empty() {
        return Err(messages::INVALID_INPUT.to_string());
    }
    let (bom, content) = split_bom(raw_file_text);
    let normalized = normalize_to_lf(content);
    let applied = apply_edits_to_normalized_content(normalized.as_str(), edits, path)?;
    // Without any CR the original is the normalised text, and the normalised result is final.
    let body = if content.contains('\r') {
        apply_replacements_to_original(content, applied.replacements.as_slice())?
    } else {
        applied.new_content.clone()
    };
    let mut new_content = String::with_capacity(bom.len() + body.len());
    new_content.push_str(bom);
    new_content.push_str(body.as_str());
    Ok(EditOutcome {
        new_content,
        replaced: edits.len(),
        applied,
    })
}

/// An edit with LF line endings and the fuzzy-normalised form of its old text.
struct PreparedEdit {
    old_text: String,
    new_text: String,
    fuzzy_old_text: String,
}

/// An edit's match in the replacement base.
struct MatchedEdit {
    edit_index: usize,
    replacement: Replacement,
}

/// Pi's `applyEditsToNormalizedContent`. All edits are matched against the same original content.
/// If any edit needs fuzzy matching, every edit is matched in the fuzzy-normalised content, and the
/// changes are then widened to whole lines of the original so untouched lines keep their bytes.
pub fn apply_edits_to_normalized_content(
    normalized_content: &str,
    edits: &[Edit],
    path: &str,
) -> Result<AppliedEdits, String> {
    let total = edits.len();
    let prepared = prepare(edits);
    for (index, edit) in prepared.iter().enumerate() {
        if edit.old_text.is_empty() {
            return Err(messages::empty_old_text(path, index, total));
        }
    }

    let fuzzy_content = normalize_for_fuzzy_match(normalized_content);
    let used_fuzzy_match = prepared.iter().any(|edit: &PreparedEdit| {
        let found = find_with(
            normalized_content,
            fuzzy_content.as_str(),
            edit.old_text.as_str(),
            edit.fuzzy_old_text.as_str(),
        );
        matches!(found, Some(m) if m.used_fuzzy_match)
    });
    // Pi normalises the replacement base again for each search. The normalised content of the fuzzy
    // base is computed once here instead.
    let twice_normalized: String = if used_fuzzy_match {
        normalize_for_fuzzy_match(fuzzy_content.as_str())
    } else {
        String::new()
    };
    let (base, fuzzy_base) = if used_fuzzy_match {
        (fuzzy_content.as_str(), twice_normalized.as_str())
    } else {
        (normalized_content, fuzzy_content.as_str())
    };

    let mut matched = match_all(base, fuzzy_base, prepared.as_slice(), path)?;
    // Sorting by (position, edit index) is the stable sort by position that Pi's `Array.sort` does.
    matched.sort_by(|a: &MatchedEdit, b: &MatchedEdit| {
        match a.replacement.match_index.cmp(&b.replacement.match_index) {
            Ordering::Equal => a.edit_index.cmp(&b.edit_index),
            other => other,
        }
    });
    check_overlap(matched.as_slice(), path)?;
    let sorted: Vec<Replacement> = matched
        .into_iter()
        .map(|m: MatchedEdit| m.replacement)
        .collect();

    let replacements = if used_fuzzy_match {
        widen_replacements_to_lines(normalized_content, base, sorted.as_slice())?
    } else {
        sorted
    };
    let new_content = apply_replacements(normalized_content, replacements.as_slice(), 0)?;
    if new_content.as_str() == normalized_content {
        return Err(messages::no_change(path, total));
    }
    Ok(AppliedEdits {
        base_content: normalized_content.to_string(),
        new_content,
        replacements,
    })
}

fn prepare(edits: &[Edit]) -> Vec<PreparedEdit> {
    let mut prepared = Vec::with_capacity(edits.len());
    for edit in edits {
        let old_text = normalize_to_lf(edit.old_text.as_str());
        let fuzzy_old_text = normalize_for_fuzzy_match(old_text.as_str());
        prepared.push(PreparedEdit {
            old_text,
            new_text: normalize_to_lf(edit.new_text.as_str()),
            fuzzy_old_text,
        });
    }
    prepared
}

/// Finds every edit in `base`, in edit order; the first edit that is missing or not unique fails.
fn match_all(
    base: &str,
    fuzzy_base: &str,
    edits: &[PreparedEdit],
    path: &str,
) -> Result<Vec<MatchedEdit>, String> {
    let total = edits.len();
    let mut matched = Vec::with_capacity(total);
    for (index, edit) in edits.iter().enumerate() {
        let old_text = edit.old_text.as_str();
        let fuzzy_old_text = edit.fuzzy_old_text.as_str();
        let found = find_with(base, fuzzy_base, old_text, fuzzy_old_text)
            .ok_or_else(|| messages::not_found(path, index, total))?;
        // Uniqueness is always counted in fuzzy-normalised text, even after an exact match.
        let occurrences = count_split_pieces_minus_one(fuzzy_base, fuzzy_old_text);
        if occurrences > 1 {
            return Err(messages::duplicate(path, index, total, occurrences));
        }
        let replacement = Replacement {
            match_index: found.index,
            match_length: found.length,
            new_text: edit.new_text.clone(),
        };
        matched.push(MatchedEdit {
            edit_index: index,
            replacement,
        });
    }
    Ok(matched)
}

/// Reports the first pair of neighbours, in file order, where one runs into the next.
fn check_overlap(sorted: &[MatchedEdit], path: &str) -> Result<(), String> {
    let mut previous: Option<&MatchedEdit> = None;
    for current in sorted {
        if let Some(before) = previous {
            let before_end = before.replacement.match_index + before.replacement.match_length;
            if before_end > current.replacement.match_index {
                return Err(messages::overlap(
                    path,
                    before.edit_index,
                    current.edit_index,
                ));
            }
        }
        previous = Some(current);
    }
    Ok(())
}
