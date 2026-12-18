//! Every error text in its single-edit and multi-edit form, with the indices and counts Pi reports and
//! the order in which Pi checks. Expected values were confirmed against Pi's own functions run in Node.

use super::support::{expect_error, expect_written};

pub(super) const NAMES: &[&str] = &[
    "error_not_found_single_and_multi",
    "error_duplicate_single_and_multi",
    "error_empty_old_text_single_and_multi",
    "error_empty_old_text_checked_before_matching",
    "error_no_change_single_and_multi",
    "error_overlap_reports_file_order",
    "error_overlap_same_old_text_twice",
    "error_first_failing_edit_wins",
    "error_path_printed_verbatim",
];

pub(super) fn run(name: &str) -> Option<Result<(), String>> {
    match name {
        "error_not_found_single_and_multi" => Some(not_found()),
        "error_duplicate_single_and_multi" => Some(duplicate()),
        "error_empty_old_text_single_and_multi" => Some(empty_old_text()),
        "error_empty_old_text_checked_before_matching" => Some(empty_checked_first()),
        "error_no_change_single_and_multi" => Some(no_change()),
        "error_overlap_reports_file_order" => Some(overlap_file_order()),
        "error_overlap_same_old_text_twice" => Some(overlap_same_text()),
        "error_first_failing_edit_wins" => Some(first_failure_wins()),
        "error_path_printed_verbatim" => Some(path_verbatim()),
        _ => None,
    }
}

fn not_found() -> Result<(), String> {
    expect_error(
        "",
        "f",
        &[("x", "y")],
        "Could not find the exact text in f. The old text must match exactly including all whitespace and newlines.",
    )?;
    expect_error(
        "abc",
        "src/a.rs",
        &[("abc", "abc"), ("zzz", "y")],
        "Could not find edits[1] in src/a.rs. The oldText must match exactly including all whitespace and newlines.",
    )
}

fn duplicate() -> Result<(), String> {
    // Matches are counted without overlap, from the left, as JavaScript's split does.
    expect_error(
        "aaaa",
        "f",
        &[("aa", "X")],
        "Found 2 occurrences of the text in f. The text must be unique. Please provide more context to make it unique.",
    )?;
    expect_written("aaa", &[("aa", "X")], "Xa")?;
    expect_error(
        "x\nabc abc abc\n",
        "f",
        &[("x", "y"), ("abc", "1")],
        "Found 3 occurrences of edits[1] in f. Each oldText must be unique. Please provide more context to make it unique.",
    )
}

fn empty_old_text() -> Result<(), String> {
    expect_error("abc", "f", &[("", "x")], "oldText must not be empty in f.")?;
    expect_error(
        "abc",
        "f",
        &[("a", "b"), ("", "x")],
        "edits[1].oldText must not be empty in f.",
    )
}

fn empty_checked_first() -> Result<(), String> {
    // Edit 0 is missing, but every old text is checked for emptiness before any matching.
    expect_error(
        "abc",
        "f",
        &[("zzz", "1"), ("", "2")],
        "edits[1].oldText must not be empty in f.",
    )
}

fn no_change() -> Result<(), String> {
    expect_error(
        "abc",
        "f",
        &[("b", "b")],
        "No changes made to f. The replacement produced identical content. This might indicate an issue with special characters or the text not existing as expected.",
    )?;
    expect_error(
        "abc",
        "f",
        &[("a", "a"), ("c", "c")],
        "No changes made to f. The replacements produced identical content.",
    )?;
    // A CRLF old and new text both normalise to the same LF text.
    expect_error(
        "a\r\nb",
        "f",
        &[("a\r\nb", "a\nb")],
        "No changes made to f. The replacement produced identical content. This might indicate an issue with special characters or the text not existing as expected.",
    )
}

fn overlap_file_order() -> Result<(), String> {
    // edits[1] starts first in the file, so it is named first.
    expect_error(
        "abcdef",
        "f",
        &[("cdef", "X"), ("abcd", "Y")],
        "edits[1] and edits[0] overlap in f. Merge them into one edit or target disjoint regions.",
    )?;
    // Touching edits do not overlap, and the order of edits does not matter.
    expect_written("abcd", &[("cd", "Y"), ("ab", "X")], "XY")
}

fn overlap_same_text() -> Result<(), String> {
    expect_error(
        "one two",
        "f",
        &[("one", "1"), ("one", "uno")],
        "edits[0] and edits[1] overlap in f. Merge them into one edit or target disjoint regions.",
    )
}

fn first_failure_wins() -> Result<(), String> {
    // Edit 0 is a duplicate and edit 1 is missing: edit 0 is reported.
    expect_error(
        "abc abc",
        "f",
        &[("abc", "1"), ("zzz", "2")],
        "Found 2 occurrences of edits[0] in f. Each oldText must be unique. Please provide more context to make it unique.",
    )?;
    // A missing edit is reported before an overlap between earlier edits.
    expect_error(
        "abcdef",
        "f",
        &[("abcd", "1"), ("cdef", "2"), ("zzz", "3")],
        "Could not find edits[2] in f. The oldText must match exactly including all whitespace and newlines.",
    )
}

fn path_verbatim() -> Result<(), String> {
    super::support::expect_message(
        "x",
        "my dir/ファイル.txt",
        &[("x", "y")],
        "Successfully replaced 1 block(s) in my dir/ファイル.txt.",
    )?;
    expect_error(
        "x",
        "./a b/c.txt",
        &[("q", "y")],
        "Could not find the exact text in ./a b/c.txt. The old text must match exactly including all whitespace and newlines.",
    )
}
