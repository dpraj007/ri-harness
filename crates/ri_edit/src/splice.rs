//! Applying replacements: to LF-normalised text, and spliced back into the file's original text so
//! that untouched lines keep their line endings.
//!
//! Behaviour ported from Pi (packages/coding-agent/src/core/tools/edit-diff.ts, `applyReplacements`
//! and `applyReplacementsToOriginal`), MIT licence, Copyright (c) 2026 Earendil Inc.

use crate::line_endings::{LineEnding, byte_at, find_byte_from, line_ending_at};
use crate::types::Replacement;

/// Pi's `applyReplacements`: applies sorted, disjoint `replacements` to `content`, whose first byte is
/// at offset `offset` of the text the replacements were matched in. Pi applies them in reverse; for
/// sorted, disjoint replacements building the result front to back gives the same text in linear time.
///
/// Errors if a replacement lies outside `content`, splits a character, or starts before the end of
/// the previous one.
pub fn apply_replacements(
    content: &str,
    replacements: &[Replacement],
    offset: usize,
) -> Result<String, String> {
    let mut out = String::with_capacity(content.len());
    let mut position = 0;
    for replacement in replacements {
        let start = replacement
            .match_index
            .checked_sub(offset)
            .ok_or_else(|| range_error(replacement))?;
        out.push_str(slice(content, position, start, replacement)?);
        out.push_str(replacement.new_text.as_str());
        position = start.saturating_add(replacement.match_length);
    }
    out.push_str(
        content
            .get(position..)
            .ok_or_else(|| String::from("replacement ends outside the text"))?,
    );
    Ok(out)
}

/// Pi's `applyReplacementsToOriginal`: applies replacements matched in `normalize_to_lf(original)` to
/// `original` itself. Text outside the replaced ranges keeps its bytes, line endings included. Line
/// breaks in the new text take the ending of the line where the replaced range starts. A kept CR is
/// never merged with an LF after it into one CRLF: an LF is added so that the file has the line breaks
/// the diff shows.
///
/// Errors if the replacements are not sorted and disjoint or do not fit the text.
pub fn apply_replacements_to_original(
    original: &str,
    replacements: &[Replacement],
) -> Result<String, String> {
    let mut offsets = CrlfOffsets::new(original.as_bytes());
    let mut out = SeamJoiner {
        out: String::with_capacity(original.len()),
        ends_with_cr: false,
    };
    let mut position = 0;
    for replacement in replacements {
        let start = offsets.original_offset(replacement.match_index);
        out.push_part(slice(original, position, start, replacement)?);
        let ending = line_ending_at(original, start);
        if ending == LineEnding::Lf {
            out.push_part(replacement.new_text.as_str());
        } else {
            out.push_part(replacement.new_text.replace('\n', ending.as_str()).as_str());
        }
        position = offsets.original_offset(
            replacement
                .match_index
                .saturating_add(replacement.match_length),
        );
    }
    out.push_part(
        original
            .get(position..)
            .ok_or_else(|| String::from("replacement ends outside the text"))?,
    );
    Ok(out.out)
}

fn slice<'a>(
    text: &'a str,
    from: usize,
    to: usize,
    replacement: &Replacement,
) -> Result<&'a str, String> {
    if to < from {
        return Err(range_error(replacement));
    }
    text.get(from..to).ok_or_else(|| range_error(replacement))
}

fn range_error(replacement: &Replacement) -> String {
    format!(
        "replacement at {} of length {} is out of order or does not fit the text",
        replacement.match_index, replacement.match_length
    )
}

/// Maps offsets in the LF-normalised text to the original. Only CRLF changes length when normalising:
/// the LF of the n-th CRLF (at original offset p) is at p - n in the normalised text. Offsets must be
/// asked for in non-decreasing order.
struct CrlfOffsets<'a> {
    bytes: &'a [u8],
    crlf_before: usize,
    next_crlf: Option<usize>,
}

impl<'a> CrlfOffsets<'a> {
    fn new(bytes: &'a [u8]) -> CrlfOffsets<'a> {
        CrlfOffsets {
            bytes,
            crlf_before: 0,
            next_crlf: find_crlf(bytes, 0),
        }
    }

    fn original_offset(&mut self, offset: usize) -> usize {
        while let Some(at) = self.next_crlf {
            if at.saturating_sub(self.crlf_before) >= offset {
                break;
            }
            self.crlf_before += 1;
            self.next_crlf = find_crlf(self.bytes, at + 2);
        }
        offset.saturating_add(self.crlf_before)
    }
}

/// Offset of the first CR at or after `from` that is followed by LF.
fn find_crlf(bytes: &[u8], from: usize) -> Option<usize> {
    let mut search_from = from;
    loop {
        // An LF at search_from + 1 or later, so its CR would be at search_from or later.
        let line_feed = find_byte_from(bytes, b'\n', search_from.saturating_add(1))?;
        if byte_at(bytes, line_feed - 1) == Some(b'\r') {
            return Some(line_feed - 1);
        }
        search_from = line_feed;
    }
}

/// Joins parts; when one part ends with CR and the next starts with LF, adds an LF between them so
/// the CR stays a line break of its own.
struct SeamJoiner {
    out: String,
    ends_with_cr: bool,
}

impl SeamJoiner {
    fn push_part(&mut self, part: &str) {
        if part.is_empty() {
            return;
        }
        if self.ends_with_cr && part.starts_with('\n') {
            self.out.push('\n');
        }
        self.out.push_str(part);
        self.ends_with_cr = part.ends_with('\r');
    }
}
