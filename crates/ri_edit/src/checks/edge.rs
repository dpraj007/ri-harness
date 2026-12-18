//! Edge cases beyond Pi's tests. Every expected value was confirmed by running Pi's own functions
//! (copied from edit-diff.ts) in Node on the same input.

use super::support::{expect_error, expect_written};
use crate::messages::{LINE_COUNT_MISMATCH, RANGE_OUTSIDE};

pub(super) const NAMES: &[&str] = &[
    "edge_empty_fuzzy_old_text_counts_utf16_units",
    "edge_empty_fuzzy_old_text_inserts_at_start",
    "edge_empty_file",
    "edge_line_count_changed_by_normalization",
    "edge_lone_cr_file_gets_cr_line_endings",
    "edge_bom_handling",
    "edge_fuzzy_match_rewrites_touched_lines",
    "edge_crlf_in_old_text",
    "edge_new_text_line_breaks_take_crlf",
    "edge_fuzzy_multibyte_lines",
    "edge_exact_edit_rematched_in_fuzzy_base",
    "edge_trim_end_uses_javascript_whitespace",
    "edge_nfkc_subset_in_edits",
];

pub(super) fn run(name: &str) -> Option<Result<(), String>> {
    match name {
        "edge_empty_fuzzy_old_text_counts_utf16_units" => Some(empty_fuzzy_old_text_count()),
        "edge_empty_fuzzy_old_text_inserts_at_start" => Some(empty_fuzzy_old_text_insert()),
        "edge_empty_file" => Some(empty_file()),
        "edge_line_count_changed_by_normalization" => Some(line_count_changed()),
        "edge_lone_cr_file_gets_cr_line_endings" => Some(lone_cr_file()),
        "edge_bom_handling" => Some(bom_handling()),
        "edge_fuzzy_match_rewrites_touched_lines" => Some(fuzzy_rewrites_touched_lines()),
        "edge_crlf_in_old_text" => Some(crlf_in_old_text()),
        "edge_new_text_line_breaks_take_crlf" => Some(new_text_takes_crlf()),
        "edge_fuzzy_multibyte_lines" => Some(fuzzy_multibyte_lines()),
        "edge_exact_edit_rematched_in_fuzzy_base" => Some(exact_edit_rematched()),
        "edge_trim_end_uses_javascript_whitespace" => Some(trim_end_whitespace()),
        "edge_nfkc_subset_in_edits" => Some(nfkc_in_edits()),
        _ => None,
    }
}

/// An old text of only whitespace normalises to "", which JavaScript's split counts per UTF-16 unit:
/// "ab😀" has 4 units, so Pi reports 3 occurrences (not 5 bytes or 2 characters).
fn empty_fuzzy_old_text_count() -> Result<(), String> {
    expect_error(
        "ab\u{1F600}",
        "f",
        &[("   ", "X")],
        "Found 3 occurrences of the text in f. The text must be unique. Please provide more context to make it unique.",
    )
}

fn empty_fuzzy_old_text_insert() -> Result<(), String> {
    expect_written("ab", &[("  ", "X")], "Xab")?;
    expect_written("ab", &[("  ", "X"), (" \t", "Y")], "XYab")
}

fn empty_file() -> Result<(), String> {
    expect_error("", "f", &[("  ", "X")], RANGE_OUTSIDE)?;
    expect_error(
        "",
        "f",
        &[("x", "y")],
        "Could not find the exact text in f. The old text must match exactly including all whitespace and newlines.",
    )
}

/// A last line of only whitespace disappears in the fuzzy text, so Pi cannot map lines back.
fn line_count_changed() -> Result<(), String> {
    expect_error("a  \n  ", "f", &[("a\n", "b\n")], LINE_COUNT_MISMATCH)?;
    // A last line that keeps some text is fine.
    expect_written("x\u{2019}\nb  ", &[("x'", "y")], "y\nb  ")
}

fn lone_cr_file() -> Result<(), String> {
    expect_written("a\rb\rc", &[("b\n", "X\nY\n")], "a\rX\rY\rc")
}

fn bom_handling() -> Result<(), String> {
    let not_found = "Could not find the exact text in f. The old text must match exactly including all whitespace and newlines.";
    expect_error("\u{FEFF}", "f", &[("x", "y")], not_found)?;
    // Only a leading U+FEFF is a BOM; one inside a line is text.
    expect_error("a\u{FEFF}b", "f", &[("ab", "X")], not_found)?;
    expect_written("\u{FEFF}\u{FEFF}x", &[("\u{FEFF}x", "y")], "\u{FEFF}y")?;
    // At the end of a line it is trailing whitespace to trimEnd.
    expect_written("\u{FEFF}a\u{FEFF}\nb\n", &[("a\nb", "X")], "\u{FEFF}X\n")
}

fn fuzzy_rewrites_touched_lines() -> Result<(), String> {
    // A fuzzy match rewrites the lines it touches from the normalised text, even with an identical
    // new text, so this is not "no changes".
    expect_written("a  \nb\n", &[("a\n", "a\n")], "a\nb\n")?;
    // Every edit is matched in the fuzzy text once one edit needs it, and its lines are normalised too.
    expect_written(
        "keep  \nx = \u{2018}a\u{2019}\ny  \n",
        &[("y", "Y"), ("x = 'a'", "X")],
        "keep  \nX\nY\n",
    )?;
    expect_written("l1 \nl2\u{00A0}\nl3\n", &[("l1\nl2", "L")], "L\nl3\n")
}

fn crlf_in_old_text() -> Result<(), String> {
    expect_written("a\r\nb", &[("\r", "X")], "aXb")?;
    expect_written("x\ny\n", &[("x\r\ny", "Z")], "Z\n")
}

fn new_text_takes_crlf() -> Result<(), String> {
    expect_written("a\r\nb\r\n", &[("b", "x\ry")], "a\r\nx\r\ny\r\n")?;
    expect_written("a\nb\nc\n", &[("c\n", "C\n"), ("a\n", "A\n")], "A\nb\nC\n")
}

fn fuzzy_multibyte_lines() -> Result<(), String> {
    expect_written(
        "é\u{3000}\nfoo\u{2019}s\n",
        &[("foo's", "bar")],
        "é\u{3000}\nbar\n",
    )?;
    expect_written(
        "\u{03B1}  \r\n\u{03B2}\r\n",
        &[("\u{03B1}\n\u{03B2}", "\u{03B3}")],
        "\u{03B3}\r\n",
    )
}

/// Edit 0 matches the original exactly, but edit 1 needs fuzzy matching, so edit 0 is searched again
/// in the fuzzy text, where NFKC has composed "e" + U+0301 and it is gone.
fn exact_edit_rematched() -> Result<(), String> {
    expect_error(
        "e\u{0301} x\nq\u{2019}\n",
        "f",
        &[("e", "E"), ("q'", "Q")],
        "Could not find edits[0] in f. The oldText must match exactly including all whitespace and newlines.",
    )
}

fn trim_end_whitespace() -> Result<(), String> {
    let not_found = "Could not find the exact text in f. The old text must match exactly including all whitespace and newlines.";
    expect_written("tab\t\nx", &[("tab\nx", "T")], "T")?;
    expect_written("a\u{1680}\nb", &[("a\nb", "X")], "X")?;
    // U+0085 and U+200B are not whitespace to JavaScript's trimEnd.
    expect_error("a\u{0085}\nb", "f", &[("a\nb", "X")], not_found)?;
    expect_error("a\u{200B}\nb", "f", &[("a\nb", "X")], not_found)
}

fn nfkc_in_edits() -> Result<(), String> {
    expect_written("\u{FF21}\u{FF22}\n", &[("AB", "ab")], "ab\n")?;
    expect_written("x \u{2026}\n", &[("x ...", "y")], "y\n")?;
    expect_written("\u{FB01}le\n", &[("file", "doc")], "doc\n")?;
    expect_written("x\u{00B2}\n", &[("x2", "x^2")], "x^2\n")?;
    expect_written("a \u{2260} b\n", &[("a =\u{0338} b", "eq")], "eq\n")
}
