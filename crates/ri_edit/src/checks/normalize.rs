//! The helpers on their own: BOM, line endings, fuzzy normalisation and the NFKC subset. NFKC values
//! were confirmed with Node's `String.prototype.normalize("NFKC")`.

use super::support::same;
use crate::fuzzy::{count_occurrences, fuzzy_find_text, normalize_for_fuzzy_match, utf16_len};
use crate::line_endings::{LineEnding, line_ending_at, normalize_to_lf, split_bom};
use crate::nfkc_subset::{nfkc_subset, tables_are_sorted};

pub(super) const NAMES: &[&str] = &[
    "unit_split_bom",
    "unit_normalize_to_lf",
    "unit_line_ending_at",
    "unit_fuzzy_code_point_sets",
    "unit_fuzzy_strips_trailing_whitespace_per_line",
    "unit_fuzzy_is_idempotent",
    "unit_fuzzy_find_and_count",
    "unit_nfkc_tables_sorted",
    "unit_nfkc_required_subset",
    "unit_nfkc_composition",
    "unit_nfkc_leaves_other_text_alone",
];

pub(super) fn run(name: &str) -> Option<Result<(), String>> {
    match name {
        "unit_split_bom" => Some(split_bom_check()),
        "unit_normalize_to_lf" => Some(normalize_to_lf_check()),
        "unit_line_ending_at" => Some(line_ending_at_check()),
        "unit_fuzzy_code_point_sets" => Some(fuzzy_code_point_sets()),
        "unit_fuzzy_strips_trailing_whitespace_per_line" => Some(fuzzy_trailing_whitespace()),
        "unit_fuzzy_is_idempotent" => Some(fuzzy_idempotent()),
        "unit_fuzzy_find_and_count" => Some(fuzzy_find_and_count()),
        "unit_nfkc_tables_sorted" => Some(tables_are_sorted()),
        "unit_nfkc_required_subset" => Some(nfkc_required_subset()),
        "unit_nfkc_composition" => Some(nfkc_composition()),
        "unit_nfkc_leaves_other_text_alone" => Some(nfkc_leaves_other_text()),
        _ => None,
    }
}

fn split_bom_check() -> Result<(), String> {
    let (bom, text) = split_bom("\u{FEFF}\u{FEFF}x");
    same("bom", "\u{FEFF}", bom)?;
    same("text", "\u{FEFF}x", text)?;
    let (bom, text) = split_bom("x\u{FEFF}");
    same("bom", "", bom)?;
    same("text", "x\u{FEFF}", text)
}

fn normalize_to_lf_check() -> Result<(), String> {
    same(
        "mixed",
        "a\n\nb\nc\n\n",
        normalize_to_lf("a\r\r\nb\rc\n\r").as_str(),
    )?;
    same("empty", "", normalize_to_lf("").as_str())?;
    same(
        "multibyte",
        "é\n日\n😀",
        normalize_to_lf("é\r\n日\r😀").as_str(),
    )
}

fn line_ending_at_check() -> Result<(), String> {
    let cases: [(&str, usize, LineEnding); 8] = [
        ("a\r\nb", 0, LineEnding::CrLf),
        ("a\r\nb", 3, LineEnding::CrLf),
        ("a\nb\r\n", 0, LineEnding::Lf),
        ("a\nb\r\n", 2, LineEnding::CrLf),
        ("a\rb\rc", 2, LineEnding::Cr),
        ("abc", 1, LineEnding::Lf),
        ("\nabc", 0, LineEnding::Lf),
        ("x\r\ny", 99, LineEnding::CrLf),
    ];
    for (content, offset, expected) in cases {
        let actual = line_ending_at(content, offset);
        if actual != expected {
            return Err(format!(
                "{content:?} at {offset}: expected {:?}, got {:?}",
                expected.as_str(),
                actual.as_str()
            ));
        }
    }
    Ok(())
}

fn fuzzy_code_point_sets() -> Result<(), String> {
    same(
        "single quotes",
        "''''",
        normalize_for_fuzzy_match("\u{2018}\u{2019}\u{201A}\u{201B}").as_str(),
    )?;
    same(
        "double quotes",
        "\"\"\"\"",
        normalize_for_fuzzy_match("\u{201C}\u{201D}\u{201E}\u{201F}").as_str(),
    )?;
    let dashes = "\u{2010}\u{2011}\u{2012}\u{2013}\u{2014}\u{2015}\u{2212}";
    same(
        "dashes",
        "-------",
        normalize_for_fuzzy_match(dashes).as_str(),
    )?;
    let spaces = "x\u{00A0}\u{2002}\u{2003}\u{2004}\u{2005}\u{2006}\u{2007}\u{2008}\u{2009}\u{200A}\u{202F}\u{205F}\u{3000}x";
    same(
        "spaces",
        "x             x",
        normalize_for_fuzzy_match(spaces).as_str(),
    )?;
    // Neighbours of those sets are left alone.
    same(
        "neighbours",
        "\u{2016}\u{2020}\u{2213}\u{200B}",
        normalize_for_fuzzy_match("\u{2016}\u{2020}\u{2213}\u{200B}").as_str(),
    )
}

fn fuzzy_trailing_whitespace() -> Result<(), String> {
    let text = "a \t\nb\u{3000}\u{00A0}\n\u{FEFF}\nc\u{2028}\n d \n  ";
    same(
        "trimmed",
        "a\nb\n\nc\n d\n",
        normalize_for_fuzzy_match(text).as_str(),
    )
}

fn fuzzy_idempotent() -> Result<(), String> {
    let text = "x = \u{201C}a\u{201D}  \n\u{FF21}\u{00A0}b\u{2014}c\u{FB01}e\u{0301}\u{2026}\t\n";
    let once = normalize_for_fuzzy_match(text);
    let twice = normalize_for_fuzzy_match(once.as_str());
    same("normalised twice", once.as_str(), twice.as_str())
}

fn fuzzy_find_and_count() -> Result<(), String> {
    let exact = fuzzy_find_text("a\u{2019}b a'b", "a'b").ok_or("exact match not found")?;
    if exact.used_fuzzy_match || exact.index != 6 || exact.length != 3 {
        return Err(format!(
            "exact match: got index {} length {} fuzzy {}",
            exact.index, exact.length, exact.used_fuzzy_match
        ));
    }
    let fuzzy = fuzzy_find_text("x \u{201C}y\u{201D}", "\"y\"").ok_or("fuzzy match not found")?;
    if !fuzzy.used_fuzzy_match || fuzzy.index != 2 || fuzzy.length != 3 {
        return Err(format!(
            "fuzzy match: got index {} length {} fuzzy {}",
            fuzzy.index, fuzzy.length, fuzzy.used_fuzzy_match
        ));
    }
    if count_occurrences("a\u{2019}b a'b", "a'b") != 2 {
        return Err("count: expected 2 fuzzy occurrences".to_string());
    }
    if utf16_len("a\u{1F600}é") != 4 {
        return Err("utf16_len: expected 4".to_string());
    }
    Ok(())
}

fn nfkc_required_subset() -> Result<(), String> {
    let cases: [(&str, &str); 12] = [
        ("\u{FF01}\u{FF10}\u{FF21}\u{FF41}\u{FF5E}", "!0Aa~"),
        ("\u{FF5F}\u{FF60}", "\u{2985}\u{2986}"),
        ("\u{3000}\u{00A0}\u{2007}", "   "),
        (
            "\u{FB00}\u{FB01}\u{FB02}\u{FB03}\u{FB04}\u{FB05}\u{FB06}",
            "fffiflffifflstst",
        ),
        ("\u{2026}\u{2025}", "....."),
        ("\u{00B5}", "\u{03BC}"),
        ("\u{2070}\u{00B9}\u{00B2}\u{00B3}\u{2074}\u{2079}", "012349"),
        ("\u{2080}\u{2081}\u{2089}\u{208A}", "019+"),
        ("\u{037E}\u{2122}\u{2116}", ";TMNo"),
        ("\u{00BD}\u{2460}\u{2474}", "1\u{2044}21(1)"),
        ("\u{00B4}\u{00A8}", " \u{0301} \u{0308}"),
        ("\u{FFE5}\u{FFE1}", "\u{00A5}\u{00A3}"),
    ];
    for (input, expected) in cases {
        same(
            format!("nfkc of {input:?}").as_str(),
            expected,
            nfkc_subset(input).as_str(),
        )?;
    }
    Ok(())
}

fn nfkc_composition() -> Result<(), String> {
    let cases: [(&str, &str); 7] = [
        ("cafe\u{0301}", "café"),
        ("a\u{0308}\u{0304}", "\u{01DF}"),
        ("\u{017F}\u{0307}", "\u{1E61}"),
        ("=\u{0338}", "\u{2260}"),
        ("\u{FF25}\u{0301}", "\u{00C9}"),
        ("q\u{0301}", "q\u{0301}"),
        ("\u{0301}e\u{0301}\u{0301}", "\u{0301}\u{00E9}\u{0301}"),
    ];
    for (input, expected) in cases {
        same(
            format!("nfkc of {input:?}").as_str(),
            expected,
            nfkc_subset(input).as_str(),
        )?;
    }
    Ok(())
}

fn nfkc_leaves_other_text() -> Result<(), String> {
    let text = "fn main() { println!(\"héllo 日本 😀 ε ж\"); } // ' \" - ~ \t\r\n";
    same("plain text", text, nfkc_subset(text).as_str())
}
