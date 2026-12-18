//! Ported from Pi's packages/coding-agent/test/tools.test.ts, `describe("edit tool")`, and
//! test/edit-tool-legacy-input.test.ts ("prepared args execute correctly"). Pi is MIT licensed,
//! Copyright (c) 2026 Earendil Inc. Tests of file access (ENOENT, EACCES) and of the diff belong to
//! the caller and are not ported.

use super::support::{applied, expect_error, expect_message, expect_written, same};
use crate::apply::apply_edits;
use crate::messages::INVALID_INPUT;

pub(super) const NAMES: &[&str] = &[
    "pi_replaces_text_in_file",
    "pi_fails_if_text_not_found",
    "pi_fails_if_text_appears_multiple_times",
    "pi_replaces_multiple_disjoint_regions",
    "pi_multi_edit_with_large_gaps_writes_all_edits",
    "pi_matches_against_original_not_incrementally",
    "pi_fails_when_edits_is_empty",
    "pi_fails_when_multi_edit_regions_overlap",
    "pi_does_not_partially_apply_edits",
    "pi_legacy_prepared_args_execute",
];

pub(super) fn run(name: &str) -> Option<Result<(), String>> {
    match name {
        "pi_replaces_text_in_file" => Some(replaces_text_in_file()),
        "pi_fails_if_text_not_found" => Some(fails_if_text_not_found()),
        "pi_fails_if_text_appears_multiple_times" => Some(fails_if_text_appears_multiple_times()),
        "pi_replaces_multiple_disjoint_regions" => Some(replaces_multiple_disjoint_regions()),
        "pi_multi_edit_with_large_gaps_writes_all_edits" => Some(multi_edit_with_large_gaps()),
        "pi_matches_against_original_not_incrementally" => Some(matches_against_original()),
        "pi_fails_when_edits_is_empty" => Some(fails_when_edits_is_empty()),
        "pi_fails_when_multi_edit_regions_overlap" => Some(fails_when_regions_overlap()),
        "pi_does_not_partially_apply_edits" => Some(does_not_partially_apply()),
        "pi_legacy_prepared_args_execute" => Some(legacy_prepared_args_execute()),
        _ => None,
    }
}

fn replaces_text_in_file() -> Result<(), String> {
    expect_written("Hello, world!", &[("world", "testing")], "Hello, testing!")?;
    expect_message(
        "Hello, world!",
        "edit-test.txt",
        &[("world", "testing")],
        "Successfully replaced 1 block(s) in edit-test.txt.",
    )
}

fn fails_if_text_not_found() -> Result<(), String> {
    expect_error(
        "Hello, world!",
        "edit-test.txt",
        &[("nonexistent", "testing")],
        "Could not find the exact text in edit-test.txt. The old text must match exactly including all whitespace and newlines.",
    )
}

fn fails_if_text_appears_multiple_times() -> Result<(), String> {
    expect_error(
        "foo foo foo",
        "edit-test.txt",
        &[("foo", "bar")],
        "Found 3 occurrences of the text in edit-test.txt. The text must be unique. Please provide more context to make it unique.",
    )
}

fn replaces_multiple_disjoint_regions() -> Result<(), String> {
    let pairs = [("alpha\n", "ALPHA\n"), ("gamma\n", "GAMMA\n")];
    expect_written(
        "alpha\nbeta\ngamma\ndelta\n",
        &pairs,
        "ALPHA\nbeta\nGAMMA\ndelta\n",
    )?;
    expect_message(
        "alpha\nbeta\ngamma\ndelta\n",
        "edit-multi.txt",
        &pairs,
        "Successfully replaced 2 block(s) in edit-multi.txt.",
    )
}

/// Pi's "should collapse large unchanged gaps in multi-edit diffs" checks the diff; here only the
/// written text, which the same edits must produce.
fn multi_edit_with_large_gaps() -> Result<(), String> {
    let mut original = String::new();
    let mut expected = String::new();
    for i in 1..=600 {
        original.push_str(format!("line {i:03}\n").as_str());
        let upper = i == 100 || i == 300 || i == 500;
        let word = if upper { "LINE" } else { "line" };
        expected.push_str(format!("{word} {i:03}\n").as_str());
    }
    let pairs = [
        ("line 100\n", "LINE 100\n"),
        ("line 300\n", "LINE 300\n"),
        ("line 500\n", "LINE 500\n"),
    ];
    expect_written(original.as_str(), &pairs, expected.as_str())
}

fn matches_against_original() -> Result<(), String> {
    expect_written(
        "foo\nbar\nbaz\n",
        &[("foo\n", "foo bar\n"), ("bar\n", "BAR\n")],
        "foo bar\nBAR\nbaz\n",
    )
}

fn fails_when_edits_is_empty() -> Result<(), String> {
    match apply_edits("hello\nworld\n", "edit-empty-edits.txt", &[]) {
        Ok(outcome) => Err(format!(
            "expected the invalid-input error, wrote {:?}",
            outcome.new_content
        )),
        Err(error) => same("error", INVALID_INPUT, error.as_str()),
    }
}

fn fails_when_regions_overlap() -> Result<(), String> {
    expect_error(
        "one\ntwo\nthree\n",
        "edit-overlap.txt",
        &[
            ("one\ntwo\n", "ONE\nTWO\n"),
            ("two\nthree\n", "TWO\nTHREE\n"),
        ],
        "edits[0] and edits[1] overlap in edit-overlap.txt. Merge them into one edit or target disjoint regions.",
    )
}

fn does_not_partially_apply() -> Result<(), String> {
    // An error carries no text to write, so the caller leaves the file as it was.
    expect_error(
        "alpha\nbeta\ngamma\n",
        "edit-no-partial.txt",
        &[("alpha\n", "ALPHA\n"), ("missing\n", "MISSING\n")],
        "Could not find edits[1] in edit-no-partial.txt. The oldText must match exactly including all whitespace and newlines.",
    )
}

fn legacy_prepared_args_execute() -> Result<(), String> {
    let edits = crate::prepare::prepare_and_validate(
        crate::prepare::EditsArg::Absent,
        Some("before"),
        Some("after"),
    )?;
    let outcome = apply_edits("before\n", "legacy.txt", edits.as_slice())?;
    same("written text", "after\n", outcome.new_content.as_str())?;
    let message = crate::messages::success_message("legacy.txt", outcome.replaced);
    same(
        "success message",
        "Successfully replaced 1 block(s) in legacy.txt.",
        message.as_str(),
    )?;
    // The same through the helper, which the other checks use.
    let again = applied("before\n", "legacy.txt", &[("before", "after")])?;
    same("written text", "after\n", again.new_content.as_str())
}
