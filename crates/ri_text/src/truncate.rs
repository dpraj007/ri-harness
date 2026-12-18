//! Head and tail truncation with Pi's limits.
//!
//! Ported from Pi's `packages/coding-agent/src/core/tools/truncate.ts` (MIT, Copyright (c) 2026
//! Earendil Inc.). The model sees this output, so the behaviour follows the TypeScript exactly,
//! including its quirks. Lines are counted as Pi's `splitLinesForCounting` does: `split("\n")`, with
//! the final empty element dropped when the text ends in `"\n"`, and no lines at all for `""`.
//!
//! Both functions work on byte offsets into the input instead of building a list of lines: the kept
//! lines are always one contiguous slice of it.

use crate::js_text::{is_js_blank, prefix, slice_head, utf16_len_exceeds};

/// Pi's default line limit.
pub const DEFAULT_MAX_LINES: usize = 2000;
/// Pi's default byte limit, 50 * 1024 (50KB).
pub const DEFAULT_MAX_BYTES: usize = 51_200;
/// Pi's limit for one grep match line, in UTF-16 code units.
pub const GREP_MAX_LINE_LENGTH: usize = 500;

/// Which limit cut the output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TruncatedBy {
    Lines,
    Bytes,
}

impl TruncatedBy {
    /// The value Pi stores in `truncatedBy`.
    pub fn as_str(self) -> &'static str {
        match self {
            TruncatedBy::Lines => "lines",
            TruncatedBy::Bytes => "bytes",
        }
    }
}

/// Pi's `TruncationResult`, field for field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TruncationResult {
    pub content: String,
    pub truncated: bool,
    pub truncated_by: Option<TruncatedBy>,
    pub total_lines: usize,
    pub total_bytes: usize,
    pub output_lines: usize,
    pub output_bytes: usize,
    pub last_line_partial: bool,
    pub first_line_exceeds_limit: bool,
    pub max_lines: usize,
    pub max_bytes: usize,
}

/// Pi's `splitLinesForCounting(content).length`.
pub fn count_lines(content: &str) -> usize {
    if content.is_empty() {
        return 0;
    }
    let mut newlines: usize = 0;
    for b in content.bytes() {
        if b == b'\n' {
            newlines += 1;
        }
    }
    if content.ends_with('\n') {
        newlines
    } else {
        newlines + 1
    }
}

fn find_newline(bytes: &[u8], from: usize) -> Option<usize> {
    let mut index = from;
    while index < bytes.len() {
        if bytes.get(index) == Some(&b'\n') {
            return Some(index);
        }
        index += 1;
    }
    None
}

fn rfind_newline(bytes: &[u8], before: usize) -> Option<usize> {
    let mut index = before;
    while index > 0 {
        index -= 1;
        if bytes.get(index) == Some(&b'\n') {
            return Some(index);
        }
    }
    None
}

fn untruncated(
    content: &str,
    total_lines: usize,
    max_lines: usize,
    max_bytes: usize,
) -> TruncationResult {
    TruncationResult {
        content: content.to_string(),
        truncated: false,
        truncated_by: None,
        total_lines,
        total_bytes: content.len(),
        output_lines: total_lines,
        output_bytes: content.len(),
        last_line_partial: false,
        first_line_exceeds_limit: false,
        max_lines,
        max_bytes,
    }
}

/// Pi's `truncateHead`: keeps whole lines from the start. If the first line alone is over the byte
/// limit, the content is empty and `first_line_exceeds_limit` is set.
pub fn truncate_head(content: &str, max_lines: usize, max_bytes: usize) -> TruncationResult {
    let total_lines = count_lines(content);
    let total_bytes = content.len();
    if total_lines <= max_lines && total_bytes <= max_bytes {
        return untruncated(content, total_lines, max_lines, max_bytes);
    }
    let bytes = content.as_bytes();
    let first_line_bytes = find_newline(bytes, 0).unwrap_or(bytes.len());
    if first_line_bytes > max_bytes {
        return TruncationResult {
            content: String::new(),
            truncated: true,
            truncated_by: Some(TruncatedBy::Bytes),
            total_lines,
            total_bytes,
            output_lines: 0,
            output_bytes: 0,
            last_line_partial: false,
            first_line_exceeds_limit: true,
            max_lines,
            max_bytes,
        };
    }

    let mut output_lines: usize = 0;
    let mut output_bytes: usize = 0;
    let mut output_end: usize = 0;
    let mut line_start: usize = 0;
    // Pi starts with "lines": text that is only over the byte limit because of its final newline
    // keeps every line and still reports "lines".
    let mut truncated_by = TruncatedBy::Lines;
    while output_lines < total_lines && output_lines < max_lines {
        let line_end = find_newline(bytes, line_start).unwrap_or(bytes.len());
        let separator = if output_lines > 0 { 1 } else { 0 };
        let line_bytes = line_end - line_start + separator;
        if output_bytes + line_bytes > max_bytes {
            truncated_by = TruncatedBy::Bytes;
            break;
        }
        output_bytes += line_bytes;
        output_end = line_end;
        output_lines += 1;
        line_start = line_end + 1;
    }
    if output_lines >= max_lines && output_bytes <= max_bytes {
        truncated_by = TruncatedBy::Lines;
    }

    let kept = prefix(content, output_end);
    TruncationResult {
        content: kept.to_string(),
        truncated: true,
        truncated_by: Some(truncated_by),
        total_lines,
        total_bytes,
        output_lines,
        output_bytes: kept.len(),
        last_line_partial: false,
        first_line_exceeds_limit: false,
        max_lines,
        max_bytes,
    }
}

/// Pi's `truncateStringToBytesFromEnd`, as an offset into `line`: the start of the last `max_bytes`
/// bytes, moved forward to the next character boundary.
fn tail_cut(line: &str, max_bytes: usize) -> usize {
    if line.len() <= max_bytes {
        return 0;
    }
    let mut start = line.len() - max_bytes;
    while start < line.len() && !line.is_char_boundary(start) {
        start += 1;
    }
    start
}

/// The state of `truncate_tail`'s walk from the last line backwards.
struct TailWalk {
    output_lines: usize,
    output_bytes: usize,
    output_start: usize,
    all_blank: bool,
    last_line_partial: bool,
    truncated_by: TruncatedBy,
}

/// Pi's `truncateTail`: keeps whole lines from the end. When the line that does not fit is the last
/// line, or a non-blank line followed only by blank lines, it keeps the end of that line and sets
/// `last_line_partial`.
pub fn truncate_tail(content: &str, max_lines: usize, max_bytes: usize) -> TruncationResult {
    let total_lines = count_lines(content);
    let total_bytes = content.len();
    if total_lines <= max_lines && total_bytes <= max_bytes {
        return untruncated(content, total_lines, max_lines, max_bytes);
    }
    let bytes = content.as_bytes();
    // The counted lines end before a final "\n".
    let body_end = if content.ends_with('\n') {
        content.len() - 1
    } else {
        content.len()
    };
    let mut walk = TailWalk {
        output_lines: 0,
        output_bytes: 0,
        output_start: body_end,
        all_blank: true,
        last_line_partial: false,
        truncated_by: TruncatedBy::Lines,
    };
    let mut lines_left = total_lines;
    let mut line_end = body_end;
    while lines_left > 0 && walk.output_lines < max_lines {
        let line_start = match rfind_newline(bytes, line_end) {
            Some(newline) => newline + 1,
            None => 0,
        };
        let line = content.get(line_start..line_end).unwrap_or("");
        if !take_tail_line(&mut walk, line, line_start, max_bytes) {
            break;
        }
        lines_left -= 1;
        if line_start == 0 {
            break;
        }
        line_end = line_start - 1;
    }
    if walk.output_lines >= max_lines && walk.output_bytes <= max_bytes {
        walk.truncated_by = TruncatedBy::Lines;
    }

    let kept = content.get(walk.output_start..body_end).unwrap_or("");
    TruncationResult {
        content: kept.to_string(),
        truncated: true,
        truncated_by: Some(walk.truncated_by),
        total_lines,
        total_bytes,
        output_lines: walk.output_lines,
        output_bytes: kept.len(),
        last_line_partial: walk.last_line_partial,
        first_line_exceeds_limit: false,
        max_lines,
        max_bytes,
    }
}

/// One step of `truncate_tail`. Returns false when the walk stops at this line.
fn take_tail_line(walk: &mut TailWalk, line: &str, line_start: usize, max_bytes: usize) -> bool {
    let separator = if walk.output_lines > 0 { 1 } else { 0 };
    let line_bytes = line.len() + separator;
    if walk.output_bytes + line_bytes <= max_bytes {
        walk.output_start = line_start;
        walk.output_bytes += line_bytes;
        walk.output_lines += 1;
        if walk.all_blank {
            walk.all_blank = is_js_blank(line);
        }
        return true;
    }
    walk.truncated_by = TruncatedBy::Bytes;
    // Pi's `remainingBytes = maxBytes - outputBytesCount - separator` may be negative; it only takes
    // part of the line when it is positive (or when nothing was kept yet).
    let room_positive = max_bytes - walk.output_bytes > separator;
    if walk.output_lines == 0 || (walk.all_blank && room_positive && !is_js_blank(line)) {
        let remaining = max_bytes - walk.output_bytes - separator;
        let cut = tail_cut(line, remaining);
        walk.output_start = line_start + cut;
        walk.output_bytes += separator + (line.len() - cut);
        walk.output_lines += 1;
        walk.last_line_partial = true;
    }
    false
}

/// Pi's `truncateLine`: cuts a line longer than `max_chars` UTF-16 code units and appends
/// `"... [truncated]"`. Returns the text and whether it was cut.
pub fn truncate_line(line: &str, max_chars: usize) -> (String, bool) {
    if !utf16_len_exceeds(line, max_chars) {
        return (line.to_string(), false);
    }
    (
        format!("{}... [truncated]", slice_head(line, max_chars)),
        true,
    )
}
