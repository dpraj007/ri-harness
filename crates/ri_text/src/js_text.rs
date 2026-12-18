//! JavaScript string semantics that Pi's output depends on: UTF-16 lengths, `String.prototype.trim`
//! whitespace, and surrogate-safe slicing.
//!
//! The behaviour is ported from Pi's `packages/coding-agent/src/core/tools/truncate.ts`
//! (MIT, Copyright (c) 2026 Earendil Inc.).

/// Whether `c` is removed by JavaScript's `String.prototype.trim`: WhiteSpace (including U+FEFF and
/// every Zs character) and LineTerminator. Rust's `char::is_whitespace` differs: it also accepts U+0085
/// and rejects U+FEFF, so it must not be used where Pi calls `trim()`.
pub(crate) fn is_js_whitespace(c: char) -> bool {
    matches!(
        c as u32,
        0x09..=0x0D
            | 0x20
            | 0xA0
            | 0x1680
            | 0x2000..=0x200A
            | 0x2028
            | 0x2029
            | 0x202F
            | 0x205F
            | 0x3000
            | 0xFEFF
    )
}

/// Pi's `text.trim().length === 0`.
pub(crate) fn is_js_blank(text: &str) -> bool {
    for c in text.chars() {
        if !is_js_whitespace(c) {
            return false;
        }
    }
    true
}

/// The number of UTF-16 code units `c` takes in a JavaScript string.
pub(crate) fn utf16_units(c: char) -> usize {
    if (c as u32) > 0xFFFF { 2 } else { 1 }
}

/// Whether JavaScript's `text.length` would exceed `max_units`. Stops scanning once it does.
pub(crate) fn utf16_len_exceeds(text: &str, max_units: usize) -> bool {
    // Every char is at least one unit, so a short UTF-8 text cannot exceed the limit.
    if text.len() <= max_units {
        return false;
    }
    let mut units: usize = 0;
    for c in text.chars() {
        units += utf16_units(c);
        if units > max_units {
            return true;
        }
    }
    false
}

/// `&text[..end]` without a panic path: `end` always comes from a char boundary here.
pub(crate) fn prefix(text: &str, end: usize) -> &str {
    text.get(..end).unwrap_or("")
}

/// `&text[start..]` without a panic path: `start` always comes from a char boundary here.
pub(crate) fn suffix(text: &str, start: usize) -> &str {
    text.get(start..).unwrap_or("")
}

/// Pi's `sliceHead`: at most the first `max_units` UTF-16 code units of `text`, without splitting a
/// surrogate pair (a character that would be cut in half is left out whole).
pub fn slice_head(text: &str, max_units: usize) -> &str {
    let mut units: usize = 0;
    for (index, c) in text.char_indices() {
        let next = units + utf16_units(c);
        if next > max_units {
            return prefix(text, index);
        }
        units = next;
    }
    text
}

/// Pi's `sliceTail`: at most the last `max_units` UTF-16 code units of `text`, without splitting a
/// surrogate pair.
pub fn slice_tail(text: &str, max_units: usize) -> &str {
    let mut units: usize = 0;
    let mut start = text.len();
    for (index, c) in text.char_indices().rev() {
        let next = units + utf16_units(c);
        if next > max_units {
            break;
        }
        units = next;
        start = index;
    }
    suffix(text, start)
}
