//! The text the `read` tool returns for a text file, without the file system.
//!
//! Ported from Pi's `packages/coding-agent/src/core/tools/read.ts` (MIT, Copyright (c) 2026 Earendil
//! Inc.): the whole-file selection (`selectLinesFromBuffer`) and the notices built in `execute`. Pi's
//! streaming path is tested upstream to give the same output, so one function covers both.

use crate::size::format_size;
use crate::truncate::{DEFAULT_MAX_BYTES, DEFAULT_MAX_LINES, truncate_head};

/// Byte range of the lines `from..to` (0-based, `to` exclusive) of `text` split on `"\n"`, joined with
/// `"\n"`. Callers guarantee `from < to <= line count`.
fn line_range(text: &str, from: usize, to: usize) -> (usize, usize) {
    let mut line: usize = 0;
    let mut start: usize = 0;
    let mut end: usize = text.len();
    for (index, b) in text.bytes().enumerate() {
        if b != b'\n' {
            continue;
        }
        line += 1;
        if line == from {
            start = index + 1;
        }
        if line == to {
            end = index;
            break;
        }
    }
    (start, end)
}

/// JavaScript's `text.split("\n").length`.
fn split_len(text: &str) -> i64 {
    let mut lines: i64 = 1;
    for b in text.bytes() {
        if b == b'\n' {
            lines += 1;
        }
    }
    lines
}

/// JavaScript's `Array.prototype.slice(start, end)` bounds for `length` items, with `start` already
/// in `0..length`. Returns the exclusive end.
fn slice_end(length: i64, end: Option<i64>) -> i64 {
    match end {
        None => length,
        Some(value) if value < 0 => (length + value).max(0),
        Some(value) => value.min(length),
    }
}

/// What Pi's `read` tool returns for a text file whose decoded contents are `file_text`.
///
/// `path_for_notice` is the path as Pi spells it in the first-line-too-large notice (the spelling the
/// file was found under). `offset` and `limit` are the tool arguments; Pi treats an `offset` of 0 like
/// no offset, a negative `offset` like 1, and slices with a negative `limit` the way JavaScript's
/// `Array.prototype.slice` does. `Err` carries the error message the model sees.
///
/// The text must be decoded as Pi does (`Buffer.toString("utf-8")`): invalid sequences become U+FFFD
/// (`String::from_utf8_lossy` matches) and a byte order mark is kept.
pub fn read_output(
    file_text: &str,
    path_for_notice: &str,
    offset: Option<i64>,
    limit: Option<i64>,
) -> Result<String, String> {
    // Pi counts `split("\n").length`: a trailing newline adds an empty last line, "" is one line.
    let total_file_lines = split_len(file_text);
    let start_line: i64 = match offset {
        Some(value) if value != 0 => value.saturating_sub(1).max(0),
        _ => 0,
    };
    if start_line >= total_file_lines {
        let shown = match offset {
            Some(value) => value.to_string(),
            None => "undefined".to_string(),
        };
        return Err(format!(
            "Offset {shown} is beyond end of file ({total_file_lines} lines total)"
        ));
    }

    // Pi: allLines.slice(startLine, min(startLine + limit, allLines.length)).join("\n")
    let end_line = limit.map(|value: i64| start_line.saturating_add(value).min(total_file_lines));
    let to = slice_end(total_file_lines, end_line);
    let selected = if to > start_line {
        let (start, end) = line_range(file_text, start_line as usize, to as usize);
        file_text.get(start..end).unwrap_or("")
    } else {
        ""
    };
    let truncation = truncate_head(selected, DEFAULT_MAX_LINES, DEFAULT_MAX_BYTES);

    let start_display = start_line + 1;
    if truncation.first_line_exceeds_limit {
        let first_line_bytes = selected.find('\n').unwrap_or(selected.len());
        return Ok(format!(
            "[Line {start_display} is {}, exceeds {} limit. Use bash: sed -n '{start_display}p' {path_for_notice} | head -c {DEFAULT_MAX_BYTES}]",
            format_size(first_line_bytes),
            format_size(DEFAULT_MAX_BYTES),
        ));
    }
    if truncation.truncated {
        let end_display = start_display + truncation.output_lines as i64 - 1;
        let next_offset = end_display + 1;
        let notice = match truncation.truncated_by {
            Some(crate::truncate::TruncatedBy::Lines) => format!(
                "\n\n[Showing lines {start_display}-{end_display} of {total_file_lines}. Use offset={next_offset} to continue.]"
            ),
            _ => format!(
                "\n\n[Showing lines {start_display}-{end_display} of {total_file_lines} ({} limit). Use offset={next_offset} to continue.]",
                format_size(DEFAULT_MAX_BYTES),
            ),
        };
        return Ok(format!("{}{notice}", truncation.content));
    }
    // Pi: userLimitedLines = min(startLine + limit, total) - startLine, compared and shown as
    // startLine + userLimitedLines, which is `end_line` itself.
    if let Some(limited_end) = end_line
        && limited_end < total_file_lines
    {
        // Saturating: a huge negative limit must not overflow (JavaScript would print a float).
        let remaining = total_file_lines.saturating_sub(limited_end);
        let next_offset = limited_end + 1;
        return Ok(format!(
            "{}\n\n[{remaining} more lines in file. Use offset={next_offset} to continue.]",
            truncation.content
        ));
    }
    Ok(truncation.content)
}
