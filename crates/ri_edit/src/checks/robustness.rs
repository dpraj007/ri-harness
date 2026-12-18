//! Large inputs, many edits and random inputs: the algorithm must finish quickly and never panic.

use super::support::{Lcg, same, same_number};
use crate::apply::apply_edits;
use crate::line_endings::{normalize_to_lf, strip_bom};
use crate::types::Edit;

pub(super) const NAMES: &[&str] = &[
    "robust_large_file_exact_and_fuzzy",
    "robust_many_edits",
    "robust_random_inputs_never_panic",
];

pub(super) fn run(name: &str) -> Option<Result<(), String>> {
    match name {
        "robust_large_file_exact_and_fuzzy" => Some(large_file()),
        "robust_many_edits" => Some(many_edits()),
        "robust_random_inputs_never_panic" => Some(random_inputs()),
        _ => None,
    }
}

/// About 3 MB with CRLF endings: an exact edit near the end, then a fuzzy one.
fn large_file() -> Result<(), String> {
    let mut original = String::new();
    for i in 0..150_000 {
        original.push_str(format!("let value_{i} = {i};  \r\n").as_str());
    }
    original.push_str("const last = \u{201C}end\u{201D};\r\n");
    let edits = [Edit::new(
        "let value_149999 = 149999;",
        "let value_149999 = 0;",
    )];
    let outcome = apply_edits(original.as_str(), "big.rs", &edits)?;
    let expected_tail = "let value_149999 = 0;  \r\nconst last = \u{201C}end\u{201D};\r\n";
    if !outcome.new_content.ends_with(expected_tail) {
        return Err(format!(
            "exact edit: unexpected tail {:?}",
            tail(outcome.new_content.as_str())
        ));
    }
    same_number(
        "exact edit length",
        original.len() - 5,
        outcome.new_content.len(),
    )?;

    let fuzzy = [Edit::new("const last = \"end\";", "const last = \"END\";")];
    let outcome = apply_edits(original.as_str(), "big.rs", &fuzzy)?;
    let expected_tail = "let value_149999 = 149999;  \r\nconst last = \"END\";\r\n";
    if !outcome.new_content.ends_with(expected_tail) {
        return Err(format!(
            "fuzzy edit: unexpected tail {:?}",
            tail(outcome.new_content.as_str())
        ));
    }
    // Every untouched line keeps its trailing spaces and CRLF.
    same_number(
        "fuzzy edit length",
        original.len() - 4,
        outcome.new_content.len(),
    )
}

fn tail(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let from = chars.len().saturating_sub(60);
    let mut out = String::new();
    for c in chars.iter().skip(from) {
        out.push(*c);
    }
    out
}

fn many_edits() -> Result<(), String> {
    let mut original = String::new();
    let mut expected = String::new();
    let mut edits = Vec::new();
    for i in 0..500 {
        original.push_str(format!("line {i:04}\n").as_str());
        expected.push_str(format!("LINE {i:04}\n").as_str());
    }
    // Listed in reverse file order, to exercise the sort.
    for i in (0..500).rev() {
        edits.push(Edit::new(
            format!("line {i:04}\n").as_str(),
            format!("LINE {i:04}\n").as_str(),
        ));
    }
    let outcome = apply_edits(original.as_str(), "f", edits.as_slice())?;
    same(
        "written text",
        expected.as_str(),
        outcome.new_content.as_str(),
    )?;
    same_number("replaced blocks", 500, outcome.replaced)
}

/// Random files and edits built from the characters that exercise every branch. Whatever happens, no
/// panic, and a success writes text that normalises to the diffed text.
fn random_inputs() -> Result<(), String> {
    let mut random = Lcg::new(7);
    let pieces = [
        "a", "b", "ab", " ", "  ", "\t", "\n", "\r\n", "\r", "\u{FEFF}", "\u{00A0}", "\u{3000}",
        "\u{2019}", "\u{201C}", "\u{2014}", "é", "e", "\u{0301}", "\u{FF41}", "\u{FB01}", "😀",
        "日本", "\u{2026}", ".",
    ];
    for run in 0..2000 {
        let raw = random_text(&mut random, &pieces, 16);
        let mut edits = Vec::new();
        for _ in 0..random.below(3) + 1 {
            let old_text = random_text(&mut random, &pieces, 4);
            let new_text = random_text(&mut random, &pieces, 3);
            edits.push(Edit::new(old_text.as_str(), new_text.as_str()));
        }
        let Ok(outcome) = apply_edits(raw.as_str(), "f", edits.as_slice()) else {
            continue;
        };
        let label = format!("run {run}: raw {raw:?}");
        let body = if raw.starts_with('\u{FEFF}') {
            strip_bom(outcome.new_content.as_str())
        } else {
            outcome.new_content.as_str()
        };
        let written = normalize_to_lf(body);
        same(
            label.as_str(),
            outcome.applied.new_content.as_str(),
            written.as_str(),
        )?;
    }
    Ok(())
}

fn random_text(random: &mut Lcg, pieces: &[&str], max_pieces: usize) -> String {
    let mut text = String::new();
    for _ in 0..random.below(max_pieces + 1) {
        text.push_str(random.pick(pieces));
    }
    text
}
