//! Unicode canonical decomposition (NFD), for the path spellings Pi tries (`path-utils.ts`).
//!
//! JavaScript's `normalize("NFD")`: every character is replaced by its full canonical decomposition
//! (Hangul syllables arithmetically), then each run of combining marks is put in canonical order (a
//! stable sort by combining class). Data in `nfd_table.rs`, generated for Unicode 16.0, the version of
//! the Node.js Pi runs on.

use crate::nfd_table::{COMBINING_CLASSES, DECOMPOSITIONS};

const HANGUL_FIRST: u32 = 0xAC00;
const HANGUL_COUNT: u32 = 11_172;
const LEAD_FIRST: u32 = 0x1100;
const VOWEL_FIRST: u32 = 0x1161;
const TRAIL_FIRST: u32 = 0x11A7;
const VOWEL_COUNT: u32 = 21;
const TRAIL_COUNT: u32 = 28;
/// Below this no character decomposes.
const FIRST_AFFECTED: u32 = 0xC0;
/// Below this no character has a combining class.
const FIRST_MARK: u32 = 0x300;

/// `text.normalize("NFD")`.
pub fn nfd(text: &str) -> String {
    if !text.chars().any(|c: char| c as u32 >= FIRST_AFFECTED) {
        return text.to_string();
    }
    let mut decomposed: Vec<char> = Vec::with_capacity(text.len());
    for c in text.chars() {
        decompose_into(c, &mut decomposed);
    }
    reorder_marks(&mut decomposed);
    decomposed.into_iter().collect()
}

fn decompose_into(c: char, out: &mut Vec<char>) {
    let code = c as u32;
    if (HANGUL_FIRST..HANGUL_FIRST + HANGUL_COUNT).contains(&code) {
        let index = code - HANGUL_FIRST;
        let lead = LEAD_FIRST + index / (VOWEL_COUNT * TRAIL_COUNT);
        let vowel = VOWEL_FIRST + (index % (VOWEL_COUNT * TRAIL_COUNT)) / TRAIL_COUNT;
        let trail = index % TRAIL_COUNT;
        push_code(lead, out);
        push_code(vowel, out);
        if trail != 0 {
            push_code(TRAIL_FIRST + trail, out);
        }
        return;
    }
    if code >= FIRST_AFFECTED
        && let Ok(at) = DECOMPOSITIONS.binary_search_by(|entry: &(u32, &str)| entry.0.cmp(&code))
        && let Some(entry) = DECOMPOSITIONS.get(at)
    {
        for d in entry.1.chars() {
            out.push(d);
        }
        return;
    }
    out.push(c);
}

fn push_code(code: u32, out: &mut Vec<char>) {
    if let Some(c) = char::from_u32(code) {
        out.push(c);
    }
}

/// The canonical combining class of `c` (0 for starters).
pub fn combining_class(c: char) -> u8 {
    let code = c as u32;
    if code < FIRST_MARK {
        return 0;
    }
    let found = COMBINING_CLASSES.binary_search_by(|range: &(u32, u32, u8)| {
        if range.1 < code {
            std::cmp::Ordering::Less
        } else if range.0 > code {
            std::cmp::Ordering::Greater
        } else {
            std::cmp::Ordering::Equal
        }
    });
    match found {
        Ok(at) => COMBINING_CLASSES.get(at).map(|range: &(u32, u32, u8)| range.2).unwrap_or(0),
        Err(_) => 0,
    }
}

/// Canonical ordering: a stable insertion sort of each run of non-starters by combining class.
fn reorder_marks(chars: &mut [char]) {
    let mut i: usize = 1;
    while i < chars.len() {
        let class = chars.get(i).map(|c: &char| combining_class(*c)).unwrap_or(0);
        if class != 0 {
            let mut j = i;
            while j > 0 {
                let before = chars.get(j - 1).map(|c: &char| combining_class(*c)).unwrap_or(0);
                if before <= class {
                    break;
                }
                chars.swap(j - 1, j);
                j -= 1;
            }
        }
        i += 1;
    }
}
