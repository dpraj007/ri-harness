//! A bounded subset of Unicode NFKC normalisation, for fuzzy matching.
//!
//! Pi's `normalizeForFuzzyMatch` starts with `text.normalize("NFKC")`. Ri has no dependencies and
//! Rattle has no Unicode normalisation tables, so this module implements NFKC only for the
//! characters that matter in source code. **This is a deliberate deviation from Pi.**
//!
//! What it does, in one pass:
//! 1. Maps each character to its NFKC form if it is in one of these blocks (data in
//!    `nfkc_map_table.rs`, generated from a JavaScript engine's NFKC, Unicode 16.0): Latin-1
//!    Supplement and Latin Extended-A/B (U+00A0-024F: NBSP, `ª º µ ¹ ² ³ ¼ ½ ¾`, `¨ ¯ ´ ¸` as space
//!    plus combining mark, `Ĳ ĳ Ŀ ŀ ŉ ſ`, `Ǆ`..`ǌ`, `Ǳ`..`ǳ`), Spacing Modifier Letters and Combining
//!    Diacritical Marks (U+02B0-036F), Greek and Cyrillic (U+0370-04FF, e.g. U+037E GREEK QUESTION
//!    MARK to `;`), Phonetic Extensions (U+1D00-1DBF), Latin Extended Additional and Greek Extended
//!    (U+1E00-1FFF), General Punctuation, superscripts, subscripts and currency (U+2000-20CF: the
//!    special spaces, U+2011, `…` to `...`, `‥`, `‼`, `″`, `⁰`..`⁹`, `₀`..`₉`, `₨`), Letterlike
//!    Symbols and Number Forms (U+2100-218F: `™`, `№`, `℃`, `Ω`, `K`, `Å`, `⅓`, `Ⅻ`), Enclosed
//!    Alphanumerics (U+2460-24FF: `①`, `⑴`, `⒈`, `Ⓐ`), CJK Symbols and Punctuation (U+3000-303F:
//!    ideographic space), the Latin ligatures U+FB00-FB06 (`ﬀ ﬁ ﬂ ﬃ ﬄ ﬅ ﬆ`), vertical, CJK
//!    compatibility and small forms (U+FE10-FE19, U+FE30-FE6B), fullwidth ASCII U+FF01-FF5E (computed
//!    as `c - 0xFEE0`), U+FF5F-FF60 and the fullwidth signs U+FFE0-FFEE.
//! 2. Composes a base character with a combining mark (U+0300-036F) that immediately follows it, when
//!    NFKC would turn the pair into one character (`e` + U+0301 to `é`, `=` + U+0338 to `≠`), and keeps
//!    composing the result with the next mark (data in `nfkc_compose_table.rs`). Bases come from
//!    ASCII, U+00A0-024F, U+0370-04FF, U+1E00-1FFF and U+2190-22FF.
//!
//! What it does not do, so where Ri can differ from Pi:
//! - Characters outside the blocks above are left alone, although NFKC changes some of them: CJK
//!   compatibility ideographs (U+F900-FAFF, U+2F800-2FA1F), Kangxi radicals (U+2F00-2FDF), Hangul
//!   compatibility and halfwidth jamo (U+3131-318E, U+FFA0-FFDC) and Hangul syllable composition,
//!   halfwidth katakana (U+FF61-FF9F), squared and parenthesised CJK (U+3200-33FF), Arabic and Hebrew
//!   presentation forms (U+FB13-FDFF, U+FE70-FEFC), mathematical alphanumerics (U+1D400-1D7FF) and
//!   others.
//! - No canonical reordering of combining marks, and a mark that does not compose with the character
//!   before it stops composition: in `a` + U+0323 + U+0302 the pair composes in both, but in
//!   `a` + U+0302 + U+0323 NFKC reorders and composes to `ậ` while this keeps `â` + U+0323. Marks
//!   outside U+0300-036F (kana voicing, Indic nuktas) never compose.
//!
//! Text with none of those characters is normalised exactly as NFKC would.

use crate::nfkc_compose_table::NFKC_COMPOSE;
use crate::nfkc_map_table::NFKC_MAP;

const FULLWIDTH_FIRST: u32 = 0xFF01;
const FULLWIDTH_LAST: u32 = 0xFF5E;
const FULLWIDTH_TO_ASCII: u32 = 0xFEE0;
const MARK_FIRST: u32 = 0x0300;
const MARK_LAST: u32 = 0x036F;
/// Below this, NFKC leaves every character alone.
const FIRST_CHANGED: u32 = 0xA0;

/// The NFKC subset of `text` described in the module documentation.
pub fn nfkc_subset(text: &str) -> String {
    if !needs_work(text) {
        return text.to_string();
    }
    let mut out = Composer {
        out: String::with_capacity(text.len()),
        last: None,
    };
    for c in text.chars() {
        let code = c as u32;
        if code < FIRST_CHANGED {
            out.push_char(c);
        } else if (FULLWIDTH_FIRST..=FULLWIDTH_LAST).contains(&code) {
            out.push_char(char::from_u32(code - FULLWIDTH_TO_ASCII).unwrap_or(c));
        } else {
            match mapped(code) {
                Some(replacement) => {
                    for r in replacement.chars() {
                        out.push_char(r);
                    }
                }
                None => out.push_char(c),
            }
        }
    }
    out.out
}

fn needs_work(text: &str) -> bool {
    text.chars().any(|c: char| c as u32 >= FIRST_CHANGED)
}

/// Builds the output, composing each combining mark with the character pushed just before it.
struct Composer {
    out: String,
    /// Byte offset and value of the last character pushed.
    last: Option<(usize, char)>,
}

impl Composer {
    fn push_char(&mut self, c: char) {
        let code = c as u32;
        if (MARK_FIRST..=MARK_LAST).contains(&code)
            && let Some((at, base)) = self.last
            && let Some(composed) = composed(base as u32, code)
        {
            self.out.truncate(at);
            self.out.push(composed);
            self.last = Some((at, composed));
            return;
        }
        self.last = Some((self.out.len(), c));
        self.out.push(c);
    }
}

/// The NFKC form of one character from the table, if the table lists it.
fn mapped(code: u32) -> Option<&'static str> {
    let mut low = 0;
    let mut high = NFKC_MAP.len();
    while low < high {
        let middle = low + (high - low) / 2;
        let (key, value) = *NFKC_MAP.get(middle)?;
        if key == code {
            return Some(value);
        }
        if key < code {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    None
}

/// The single character NFKC makes of `base` followed by `mark`, if the table lists the pair.
fn composed(base: u32, mark: u32) -> Option<char> {
    let mut low = 0;
    let mut high = NFKC_COMPOSE.len();
    while low < high {
        let middle = low + (high - low) / 2;
        let entry: [u32; 3] = *NFKC_COMPOSE.get(middle)?;
        let key_base = entry[0];
        let key_mark = entry[1];
        let result = entry[2];
        if key_base == base && key_mark == mark {
            return char::from_u32(result);
        }
        if key_base < base || (key_base == base && key_mark < mark) {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    None
}

/// Whether both tables are strictly sorted, as the binary searches need. Used by the checks.
pub(crate) fn tables_are_sorted() -> Result<(), String> {
    let mut previous: Option<u32> = None;
    for (code, _) in NFKC_MAP {
        if let Some(p) = previous
            && p >= *code
        {
            return Err(format!("NFKC_MAP is not sorted at U+{code:04X}"));
        }
        previous = Some(*code);
    }
    let mut previous_entry: Option<[u32; 3]> = None;
    for entry in NFKC_COMPOSE {
        if let Some(p) = previous_entry
            && (p[0] > entry[0] || (p[0] == entry[0] && p[1] >= entry[1]))
        {
            return Err(format!(
                "NFKC_COMPOSE is not sorted at U+{:04X} U+{:04X}",
                entry[0], entry[1]
            ));
        }
        previous_entry = Some(*entry);
    }
    Ok(())
}
