//! Byte order mark and line endings, as Pi's edit tool handles them.
//!
//! Behaviour ported from Pi (packages/coding-agent/src/core/tools/edit-diff.ts and
//! src/utils/text.ts), MIT licence, Copyright (c) 2026 Earendil Inc.

/// The byte order mark as Pi sees it after decoding: U+FEFF at the start of the text.
pub const BOM: &str = "\u{FEFF}";

/// Pi's `splitBom`: `(bom, text)`, where `bom` is `""` or `"\u{FEFF}"`. Only a leading U+FEFF counts.
pub fn split_bom(content: &str) -> (&str, &str) {
    match content.strip_prefix(BOM) {
        Some(rest) => (BOM, rest),
        None => ("", content),
    }
}

/// Pi's `stripBom`.
pub fn strip_bom(content: &str) -> &str {
    split_bom(content).1
}

/// Pi's `normalizeToLF`: CRLF becomes LF, then every remaining lone CR becomes LF.
pub fn normalize_to_lf(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut kept_from = 0;
    let mut i = 0;
    while i < bytes.len() {
        if byte_at(bytes, i) != Some(b'\r') {
            i += 1;
            continue;
        }
        // CR is ASCII, so `kept_from..i` lies on character boundaries.
        out.push_str(text.get(kept_from..i).unwrap_or(""));
        out.push('\n');
        i += if byte_at(bytes, i + 1) == Some(b'\n') {
            2
        } else {
            1
        };
        kept_from = i;
    }
    out.push_str(text.get(kept_from..).unwrap_or(""));
    out
}

/// A line ending Pi gives inserted text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineEnding {
    Lf,
    CrLf,
    Cr,
}

impl LineEnding {
    pub fn as_str(self) -> &'static str {
        match self {
            LineEnding::Lf => "\n",
            LineEnding::CrLf => "\r\n",
            LineEnding::Cr => "\r",
        }
    }
}

/// Pi's `getLineEndingAt`: the ending of the line containing byte `offset` (its own LF or CRLF, or that
/// of the line before for an unterminated last line). A lone CR only counts in a file with no LF at
/// all, where it is taken for classic Mac line endings.
pub fn line_ending_at(content: &str, offset: usize) -> LineEnding {
    let bytes = content.as_bytes();
    let line_feed = match find_byte_from(bytes, b'\n', offset) {
        Some(position) => Some(position),
        None => rfind_byte(bytes, b'\n'),
    };
    match line_feed {
        None if contains_byte(bytes, b'\r') => LineEnding::Cr,
        None => LineEnding::Lf,
        Some(position) if position > 0 && byte_at(bytes, position - 1) == Some(b'\r') => {
            LineEnding::CrLf
        }
        Some(_) => LineEnding::Lf,
    }
}

/// The byte at `index`, if any. A plain function, so comparisons never hold a generic call (Rattle
/// dialect guide, section 3.1).
pub(crate) fn byte_at(bytes: &[u8], index: usize) -> Option<u8> {
    let byte: Option<&u8> = bytes.get(index);
    byte.copied()
}

pub(crate) fn find_byte_from(bytes: &[u8], wanted: u8, from: usize) -> Option<usize> {
    let mut i = from;
    while i < bytes.len() {
        if byte_at(bytes, i) == Some(wanted) {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn rfind_byte(bytes: &[u8], wanted: u8) -> Option<usize> {
    let mut i = bytes.len();
    while i > 0 {
        i -= 1;
        if byte_at(bytes, i) == Some(wanted) {
            return Some(i);
        }
    }
    None
}

fn contains_byte(bytes: &[u8], wanted: u8) -> bool {
    find_byte_from(bytes, wanted, 0).is_some()
}
