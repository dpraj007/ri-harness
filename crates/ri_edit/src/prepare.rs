//! The argument normalisation Pi runs on the edit tool's input before validating it, without JSON.
//!
//! Behaviour ported from Pi (packages/coding-agent/src/core/tools/edit.ts, `prepareEditArguments` and
//! `validateEditInput`), MIT licence, Copyright (c) 2026 Earendil Inc.
//!
//! The caller owns the JSON. It turns the model's `edits` value into an [`EditsArg`]:
//! - an array whose items are all `{oldText: string, newText: string}` objects: `List`;
//! - a single such object: `One`;
//! - a string: parse it with the JSON crate; a parsed array or single edit object is handled as
//!   above, anything else (or a parse failure) is `Other`, as Pi leaves the string as it is;
//! - absent: `Absent`; any other value: `Other`.
//!
//! An array holding an item that is not such an object fails Pi's schema validation whatever this
//! function does, so the caller reports that schema error instead. Pi runs schema validation between
//! [`prepare_edit_arguments`] and [`validate_edit_input`]; `Absent` and `Other` without legacy fields
//! fail it there (with the schema error, not [`crate::messages::INVALID_INPUT`]).

use crate::messages::INVALID_INPUT;
use crate::types::Edit;

/// The model's `edits` argument, after the caller has decoded its JSON.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditsArg {
    Absent,
    List(Vec<Edit>),
    One(Edit),
    /// Present, but neither a list of edits nor one edit (a number, an unparseable string, ...).
    Other,
}

/// Pi's `prepareEditArguments`. A single edit becomes a one-element list. When the model also sent
/// top-level `oldText` and `newText` strings (the legacy form; both must be present), that edit is
/// appended to the list, or becomes the whole list if `edits` was not a list.
pub fn prepare_edit_arguments(
    edits: EditsArg,
    legacy_old_text: Option<&str>,
    legacy_new_text: Option<&str>,
) -> EditsArg {
    let edits = match edits {
        EditsArg::One(edit) => EditsArg::List(vec![edit]),
        other => other,
    };
    let (Some(old_text), Some(new_text)) = (legacy_old_text, legacy_new_text) else {
        return edits;
    };
    let mut list = match edits {
        EditsArg::List(list) => list,
        _ => Vec::new(),
    };
    list.push(Edit::new(old_text, new_text));
    EditsArg::List(list)
}

/// Pi's `validateEditInput`: the edits must be a list with at least one replacement.
pub fn validate_edit_input(edits: EditsArg) -> Result<Vec<Edit>, String> {
    match edits {
        EditsArg::List(list) if !list.is_empty() => Ok(list),
        _ => Err(INVALID_INPUT.to_string()),
    }
}

/// [`prepare_edit_arguments`] then [`validate_edit_input`], for a caller that has already checked the
/// schema (see the module documentation).
pub fn prepare_and_validate(
    edits: EditsArg,
    legacy_old_text: Option<&str>,
    legacy_new_text: Option<&str>,
) -> Result<Vec<Edit>, String> {
    validate_edit_input(prepare_edit_arguments(
        edits,
        legacy_old_text,
        legacy_new_text,
    ))
}
