//! Ported from Pi's packages/coding-agent/test/edit-tool-legacy-input.test.ts (`prepareArguments` and
//! stringified edits), MIT licence, Copyright (c) 2026 Earendil Inc. Parsing a JSON string is the
//! caller's job, so those tests become the `One`/`List`/`Other` cases it produces.

use super::support::{edits, same};
use crate::messages::INVALID_INPUT;
use crate::prepare::{EditsArg, prepare_and_validate, prepare_edit_arguments, validate_edit_input};

pub(super) const NAMES: &[&str] = &[
    "pi_prepare_folds_top_level_old_and_new_text",
    "pi_prepare_appends_legacy_to_existing_edits",
    "pi_prepare_passes_valid_input_through",
    "pi_prepare_wraps_single_edit",
    "pi_prepare_leaves_unparseable_edits_alone",
    "prepare_needs_both_legacy_fields",
    "prepare_validation_errors",
];

pub(super) fn run(name: &str) -> Option<Result<(), String>> {
    match name {
        "pi_prepare_folds_top_level_old_and_new_text" => Some(expect(
            prepare_edit_arguments(EditsArg::Absent, Some("before"), Some("after")),
            EditsArg::List(edits(&[("before", "after")])),
        )),
        "pi_prepare_appends_legacy_to_existing_edits" => Some(expect(
            prepare_edit_arguments(EditsArg::List(edits(&[("a", "b")])), Some("c"), Some("d")),
            EditsArg::List(edits(&[("a", "b"), ("c", "d")])),
        )),
        "pi_prepare_passes_valid_input_through" => Some(expect(
            prepare_edit_arguments(EditsArg::List(edits(&[("a", "b")])), None, None),
            EditsArg::List(edits(&[("a", "b")])),
        )),
        "pi_prepare_wraps_single_edit" => Some(single_edit()),
        "pi_prepare_leaves_unparseable_edits_alone" => Some(expect(
            prepare_edit_arguments(EditsArg::Other, None, None),
            EditsArg::Other,
        )),
        "prepare_needs_both_legacy_fields" => Some(needs_both_legacy_fields()),
        "prepare_validation_errors" => Some(validation_errors()),
        _ => None,
    }
}

fn expect(actual: EditsArg, expected: EditsArg) -> Result<(), String> {
    if actual == expected {
        return Ok(());
    }
    Err(format!("expected {expected:?}, got {actual:?}"))
}

fn single_edit() -> Result<(), String> {
    let one = crate::types::Edit::new("a", "b");
    expect(
        prepare_edit_arguments(EditsArg::One(one.clone()), None, None),
        EditsArg::List(edits(&[("a", "b")])),
    )?;
    expect(
        prepare_edit_arguments(EditsArg::One(one), Some("c"), Some("d")),
        EditsArg::List(edits(&[("a", "b"), ("c", "d")])),
    )
}

fn needs_both_legacy_fields() -> Result<(), String> {
    expect(
        prepare_edit_arguments(EditsArg::Absent, Some("before"), None),
        EditsArg::Absent,
    )?;
    expect(
        prepare_edit_arguments(EditsArg::List(Vec::new()), None, Some("after")),
        EditsArg::List(Vec::new()),
    )?;
    // Legacy fields replace an `edits` value that is not a list.
    expect(
        prepare_edit_arguments(EditsArg::Other, Some("x"), Some("y")),
        EditsArg::List(edits(&[("x", "y")])),
    )
}

fn validation_errors() -> Result<(), String> {
    for input in [
        EditsArg::Absent,
        EditsArg::Other,
        EditsArg::List(Vec::new()),
    ] {
        match validate_edit_input(input) {
            Ok(list) => {
                return Err(format!(
                    "expected the invalid-input error, got {} edit(s)",
                    list.len()
                ));
            }
            Err(error) => same("error", INVALID_INPUT, error.as_str())?,
        }
    }
    let list = prepare_and_validate(EditsArg::List(Vec::new()), Some("o"), Some("n"))?;
    if list != edits(&[("o", "n")]) {
        return Err(format!("expected one legacy edit, got {list:?}"));
    }
    Ok(())
}
