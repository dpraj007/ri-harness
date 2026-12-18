//! The expected fields of a `TruncationResult`, shared by the head and tail truncation checks.

use crate::checks::util::{by_name, same_bool, same_text, same_usize};
use crate::truncate::{TruncationResult, truncate_head, truncate_tail};

/// The fields of a `TruncationResult` a check expects (limits are checked by `head` and `tail`).
pub struct Expect<'a> {
    pub content: &'a str,
    pub truncated: bool,
    pub by: &'a str,
    pub total_lines: usize,
    pub total_bytes: usize,
    pub output_lines: usize,
    pub output_bytes: usize,
    pub partial: bool,
    pub first_exceeds: bool,
}

fn compare(label: &str, expected: &Expect, actual: &TruncationResult) -> Result<(), String> {
    same_text(
        &format!("{label} content"),
        expected.content,
        actual.content.as_str(),
    )?;
    same_bool(
        &format!("{label} truncated"),
        expected.truncated,
        actual.truncated,
    )?;
    same_text(
        &format!("{label} truncatedBy"),
        expected.by,
        by_name(actual.truncated_by),
    )?;
    same_usize(
        &format!("{label} totalLines"),
        expected.total_lines,
        actual.total_lines,
    )?;
    same_usize(
        &format!("{label} totalBytes"),
        expected.total_bytes,
        actual.total_bytes,
    )?;
    same_usize(
        &format!("{label} outputLines"),
        expected.output_lines,
        actual.output_lines,
    )?;
    same_usize(
        &format!("{label} outputBytes"),
        expected.output_bytes,
        actual.output_bytes,
    )?;
    same_bool(
        &format!("{label} lastLinePartial"),
        expected.partial,
        actual.last_line_partial,
    )?;
    same_bool(
        &format!("{label} firstLineExceedsLimit"),
        expected.first_exceeds,
        actual.first_line_exceeds_limit,
    )
}

pub fn head(
    label: &str,
    content: &str,
    max_lines: usize,
    max_bytes: usize,
    expected: &Expect,
) -> Result<(), String> {
    let actual = truncate_head(content, max_lines, max_bytes);
    same_usize(&format!("{label} maxLines"), max_lines, actual.max_lines)?;
    same_usize(&format!("{label} maxBytes"), max_bytes, actual.max_bytes)?;
    compare(label, expected, &actual)
}

pub fn tail(
    label: &str,
    content: &str,
    max_lines: usize,
    max_bytes: usize,
    expected: &Expect,
) -> Result<(), String> {
    let actual = truncate_tail(content, max_lines, max_bytes);
    same_usize(&format!("{label} maxLines"), max_lines, actual.max_lines)?;
    same_usize(&format!("{label} maxBytes"), max_bytes, actual.max_bytes)?;
    compare(label, expected, &actual)
}
