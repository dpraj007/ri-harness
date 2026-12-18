//! Checks for `truncate_line`, `slice_head` and `slice_tail`, ported from Pi's
//! `test/truncate-surrogates.test.ts`. JavaScript measures these in UTF-16 code units, so a character
//! outside the BMP counts as 2.

use crate::checks::util::{escape, same_bool, same_text};
use crate::js_text::{slice_head, slice_tail};
use crate::truncate::{GREP_MAX_LINE_LENGTH, truncate_line};

const EMOJI: &str = "\u{1F600}";

fn utf16_len(text: &str) -> usize {
    let mut units: usize = 0;
    for c in text.chars() {
        units += if (c as u32) > 0xFFFF { 2 } else { 1 };
    }
    units
}

pub fn check_truncate_line_does_not_split_emoji() -> Result<(), String> {
    // "truncateLine does not cut an emoji in half at the limit"
    let line = format!("{}{EMOJI}tail", "a".repeat(499));
    let (text, cut) = truncate_line(line.as_str(), 500);
    same_bool("wasTruncated", true, cut)?;
    same_text(
        "text",
        format!("{}... [truncated]", "a".repeat(499)).as_str(),
        text.as_str(),
    )
}

pub fn check_truncate_line_keeps_emoji_at_limit() -> Result<(), String> {
    // "truncateLine keeps an emoji that ends exactly at the limit"
    let line = format!("{}{EMOJI}tail", "a".repeat(498));
    let (text, _) = truncate_line(line.as_str(), 500);
    same_text(
        "text",
        format!("{}{EMOJI}... [truncated]", "a".repeat(498)).as_str(),
        text.as_str(),
    )
}

pub fn check_truncate_line_counts_utf16_units() -> Result<(), String> {
    // 250 emoji are 500 UTF-16 units (1000 UTF-8 bytes): exactly at the limit, not cut.
    let at_limit = EMOJI.repeat(250);
    let (text, cut) = truncate_line(at_limit.as_str(), GREP_MAX_LINE_LENGTH);
    same_bool("250 emoji cut", false, cut)?;
    same_text("250 emoji", at_limit.as_str(), text.as_str())?;
    let over = EMOJI.repeat(251);
    let (text, cut) = truncate_line(over.as_str(), GREP_MAX_LINE_LENGTH);
    same_bool("251 emoji cut", true, cut)?;
    same_text(
        "251 emoji",
        format!("{}... [truncated]", EMOJI.repeat(250)).as_str(),
        text.as_str(),
    )?;
    // 500 two-byte characters are 500 units even though they are 1000 bytes.
    let accented = "\u{e9}".repeat(500);
    let (_, cut) = truncate_line(accented.as_str(), GREP_MAX_LINE_LENGTH);
    same_bool("500 e-acute cut", false, cut)?;
    let (text, cut) = truncate_line("abc", 0);
    same_bool("zero limit cut", true, cut)?;
    same_text("zero limit", "... [truncated]", text.as_str())?;
    let (text, cut) = truncate_line("", 0);
    same_bool("empty cut", false, cut)?;
    same_text("empty", "", text.as_str())
}

pub fn check_slices_never_split_a_pair() -> Result<(), String> {
    // "sliceHead and sliceTail never split a pair"
    let text = format!("{EMOJI}x{EMOJI}");
    let length = utf16_len(text.as_str());
    for units in 0..=length + 1 {
        let head = slice_head(text.as_str(), units);
        let tail = slice_tail(text.as_str(), units);
        if !text.starts_with(head) || !text.ends_with(tail) {
            return Err(format!(
                "units {units}: head \"{}\" / tail \"{}\" are not a prefix / suffix",
                escape(head),
                escape(tail)
            ));
        }
        let floor = units.min(length).saturating_sub(1);
        if utf16_len(head) < floor || utf16_len(tail) < floor {
            return Err(format!(
                "units {units}: head {} / tail {} units, expected at least {floor}",
                utf16_len(head),
                utf16_len(tail)
            ));
        }
        if utf16_len(head) > units || utf16_len(tail) > units {
            return Err(format!("units {units}: a slice is longer than the limit"));
        }
    }
    same_text("head 1", "", slice_head(text.as_str(), 1))?;
    same_text(
        "head 3",
        format!("{EMOJI}x").as_str(),
        slice_head(text.as_str(), 3),
    )?;
    same_text("tail 1", "", slice_tail(text.as_str(), 1))?;
    same_text(
        "tail 3",
        format!("x{EMOJI}").as_str(),
        slice_tail(text.as_str(), 3),
    )
}

pub fn check_slices_match_plain_slicing() -> Result<(), String> {
    // "sliceHead and sliceTail match slice on text without surrogates"
    same_text("sliceHead(abcdef, 3)", "abc", slice_head("abcdef", 3))?;
    same_text("sliceTail(abcdef, 3)", "def", slice_tail("abcdef", 3))?;
    same_text("sliceHead(abc, 10)", "abc", slice_head("abc", 10))?;
    same_text("sliceTail(abc, 10)", "abc", slice_tail("abc", 10))?;
    same_text("sliceHead(abc, 0)", "", slice_head("abc", 0))?;
    same_text("sliceTail(abc, 0)", "", slice_tail("abc", 0))
}
