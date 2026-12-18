//! Fuzzy matching: the normalisation Pi applies when the exact text is not found, and its search and
//! occurrence count.
//!
//! Behaviour and code point sets ported from Pi (packages/coding-agent/src/core/tools/edit-diff.ts),
//! MIT licence, Copyright (c) 2026 Earendil Inc. NFKC is a bounded subset, see `nfkc_subset`.

use crate::nfkc_subset::nfkc_subset;

/// Pi's `normalizeForFuzzyMatch`: NFKC (subset), trailing whitespace stripped from every line, smart
/// quotes to ASCII quotes, Unicode dashes to `-`, special spaces to a space.
pub fn normalize_for_fuzzy_match(text: &str) -> String {
    let nfkc = nfkc_subset(text);
    let mut out = String::with_capacity(nfkc.len());
    let mut first = true;
    for line in nfkc.as_str().split('\n') {
        if !first {
            out.push('\n');
        }
        first = false;
        for c in js_trim_end(line).chars() {
            out.push(fold_punctuation(c));
        }
    }
    out
}

/// The characters JavaScript's `String.prototype.trimEnd` removes: its WhiteSpace (tab, VT, FF,
/// U+FEFF and the Zs category) and LineTerminator sets. Not Rust's `char::is_whitespace`, which differs
/// (it includes U+0085 and excludes U+FEFF).
pub fn is_js_whitespace(c: char) -> bool {
    matches!(
        c,
        '\u{0009}'..='\u{000D}'
            | '\u{0020}'
            | '\u{00A0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200A}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202F}'
            | '\u{205F}'
            | '\u{3000}'
            | '\u{FEFF}'
    )
}

/// JavaScript's `trimEnd`.
pub fn js_trim_end(s: &str) -> &str {
    s.trim_end_matches(|c: char| is_js_whitespace(c))
}

/// The three `replace` calls at the end of `normalizeForFuzzyMatch`, one character at a time.
fn fold_punctuation(c: char) -> char {
    match c {
        // Smart single quotes.
        '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}' => '\'',
        // Smart double quotes.
        '\u{201C}' | '\u{201D}' | '\u{201E}' | '\u{201F}' => '"',
        // Hyphen, non-breaking hyphen, figure dash, en dash, em dash, horizontal bar, minus.
        '\u{2010}'..='\u{2015}' | '\u{2212}' => '-',
        // NBSP, U+2002-200A spaces, narrow NBSP, medium math space, ideographic space.
        '\u{00A0}' | '\u{2002}'..='\u{200A}' | '\u{202F}' | '\u{205F}' | '\u{3000}' => ' ',
        other => other,
    }
}

/// Where an old text was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextMatch {
    /// Byte offset of the match: in the content itself for an exact match, in its fuzzy-normalised
    /// form for a fuzzy match.
    pub index: usize,
    /// Length in bytes of the matched text.
    pub length: usize,
    pub used_fuzzy_match: bool,
}

/// Pi's `fuzzyFindText`: the first exact match, or else the first match of the normalised old text in
/// the normalised content.
pub fn fuzzy_find_text(content: &str, old_text: &str) -> Option<TextMatch> {
    let fuzzy_content = normalize_for_fuzzy_match(content);
    let fuzzy_old_text = normalize_for_fuzzy_match(old_text);
    find_with(
        content,
        fuzzy_content.as_str(),
        old_text,
        fuzzy_old_text.as_str(),
    )
}

/// `fuzzy_find_text` with both normalised forms already computed, so a file is normalised once and
/// not once per edit as Pi does.
pub(crate) fn find_with(
    content: &str,
    fuzzy_content: &str,
    old_text: &str,
    fuzzy_old_text: &str,
) -> Option<TextMatch> {
    if let Some(index) = content.find(old_text) {
        return Some(TextMatch {
            index,
            length: old_text.len(),
            used_fuzzy_match: false,
        });
    }
    let index = fuzzy_content.find(fuzzy_old_text)?;
    Some(TextMatch {
        index,
        length: fuzzy_old_text.len(),
        used_fuzzy_match: true,
    })
}

/// Pi's `countOccurrences`: `fuzzyContent.split(fuzzyOldText).length - 1`.
pub fn count_occurrences(content: &str, old_text: &str) -> usize {
    let fuzzy_content = normalize_for_fuzzy_match(content);
    let fuzzy_old_text = normalize_for_fuzzy_match(old_text);
    count_split_pieces_minus_one(fuzzy_content.as_str(), fuzzy_old_text.as_str())
}

/// JavaScript's `haystack.split(needle).length - 1`, floored at 0: the number of non-overlapping
/// matches from the left. An empty needle splits into UTF-16 code units, so the count is the UTF-16
/// length minus one; this is the one count the model sees that depends on JavaScript's string units.
pub(crate) fn count_split_pieces_minus_one(haystack: &str, needle: &str) -> usize {
    if needle.is_empty() {
        return utf16_len(haystack).saturating_sub(1);
    }
    let mut count = 0;
    let mut from = 0;
    while let Some(rest) = haystack.get(from..) {
        match rest.find(needle) {
            Some(found) => {
                count += 1;
                from += found + needle.len();
            }
            None => break,
        }
    }
    count
}

/// Length of `text` in UTF-16 code units, JavaScript's `length`.
pub fn utf16_len(text: &str) -> usize {
    let mut length = 0;
    for c in text.chars() {
        length += if (c as u32) > 0xFFFF { 2 } else { 1 };
    }
    length
}
