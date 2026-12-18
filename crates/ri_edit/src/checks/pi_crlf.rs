//! Ported from Pi's packages/coding-agent/test/tools.test.ts, `describe("edit tool CRLF handling")`.
//! Pi is MIT licensed, Copyright (c) 2026 Earendil Inc. The randomised check keeps Pi's shape (random
//! lines with mixed endings, one random edit, the written text must normalise to the diffed text)
//! with Ri's own generator, plus non-ASCII lines.

use super::support::{Lcg, expect_error, expect_written, same};
use crate::apply::apply_edits_to_normalized_content;
use crate::line_endings::normalize_to_lf;
use crate::splice::apply_replacements_to_original;
use crate::types::{Edit, Replacement};

pub(super) const NAMES: &[&str] = &[
    "pi_crlf_matches_lf_old_text",
    "pi_crlf_preserved_after_edit",
    "pi_lf_preserved_for_lf_files",
    "pi_crlf_detects_duplicates_across_variants",
    "pi_bom_preserved_after_edit",
    "pi_crlf_and_bom_preserved_multi_edit",
    "pi_crlf_written_for_inserted_lines",
    "pi_lf_written_for_inserted_lines",
    "pi_crlf_kept_when_first_line_is_lf",
    "pi_lf_kept_when_first_line_is_crlf",
    "pi_lone_cr_kept_in_untouched_line",
    "pi_inserted_lines_take_replaced_line_ending_multi_edit",
    "pi_untouched_endings_kept_when_fuzzy_widens",
    "pi_lone_cr_not_merged_with_following_lf",
    "pi_inserted_cr_not_merged_with_kept_lf",
    "pi_random_mixed_endings_normalize_to_diffed_content",
];

pub(super) fn run(name: &str) -> Option<Result<(), String>> {
    match name {
        "pi_crlf_matches_lf_old_text" => Some(matches_lf_old_text()),
        "pi_crlf_preserved_after_edit" => Some(expect_written(
            "first\r\nsecond\r\nthird\r\n",
            &[("second\n", "REPLACED\n")],
            "first\r\nREPLACED\r\nthird\r\n",
        )),
        "pi_lf_preserved_for_lf_files" => Some(expect_written(
            "first\nsecond\nthird\n",
            &[("second\n", "REPLACED\n")],
            "first\nREPLACED\nthird\n",
        )),
        "pi_crlf_detects_duplicates_across_variants" => Some(duplicates_across_variants()),
        "pi_bom_preserved_after_edit" => Some(expect_written(
            "\u{FEFF}first\r\nsecond\r\nthird\r\n",
            &[("second\n", "REPLACED\n")],
            "\u{FEFF}first\r\nREPLACED\r\nthird\r\n",
        )),
        "pi_crlf_and_bom_preserved_multi_edit" => Some(expect_written(
            "\u{FEFF}first\r\nsecond\r\nthird\r\nfourth\r\n",
            &[("second\n", "SECOND\n"), ("fourth\n", "FOURTH\n")],
            "\u{FEFF}first\r\nSECOND\r\nthird\r\nFOURTH\r\n",
        )),
        "pi_crlf_written_for_inserted_lines" => Some(expect_written(
            "first\r\nsecond\r\nthird",
            &[("second\nthird", "2a\r\n2b\nthird!")],
            "first\r\n2a\r\n2b\r\nthird!",
        )),
        "pi_lf_written_for_inserted_lines" => Some(expect_written(
            "first\nsecond\nthird",
            &[("second\nthird", "2a\r\n2b\nthird!")],
            "first\n2a\n2b\nthird!",
        )),
        "pi_crlf_kept_when_first_line_is_lf" => Some(expect_written(
            "a\nb\r\nX = 1\r\n",
            &[("X = 1", "X = 2")],
            "a\nb\r\nX = 2\r\n",
        )),
        "pi_lf_kept_when_first_line_is_crlf" => {
            Some(expect_written("a\r\nb\nc", &[("c", "C")], "a\r\nb\nC"))
        }
        "pi_lone_cr_kept_in_untouched_line" => Some(expect_written(
            "a\rb\nX = 1\n",
            &[("X = 1", "X = 2")],
            "a\rb\nX = 2\n",
        )),
        "pi_inserted_lines_take_replaced_line_ending_multi_edit" => Some(expect_written(
            "lf1\nlf2\ncr1\r\ncr2\r\n",
            &[("lf1\n", "A\nB\n"), ("cr1\n", "C\nD\n")],
            "A\nB\nlf2\nC\r\nD\r\ncr2\r\n",
        )),
        "pi_untouched_endings_kept_when_fuzzy_widens" => Some(expect_written(
            "a\r\nfoo   \r\nb\n",
            &[("foo\n", "FOO\n")],
            "a\r\nFOO\r\nb\n",
        )),
        "pi_lone_cr_not_merged_with_following_lf" => Some(lone_cr_not_merged()),
        "pi_inserted_cr_not_merged_with_kept_lf" => Some(inserted_cr_not_merged()),
        "pi_random_mixed_endings_normalize_to_diffed_content" => Some(random_mixed_endings()),
        _ => None,
    }
}

fn matches_lf_old_text() -> Result<(), String> {
    expect_written(
        "line one\r\nline two\r\nline three\r\n",
        &[("line two\n", "replaced line\n")],
        "line one\r\nreplaced line\r\nline three\r\n",
    )
}

fn duplicates_across_variants() -> Result<(), String> {
    expect_error(
        "hello\r\nworld\r\n---\r\nhello\nworld\n",
        "mixed-endings.txt",
        &[("hello\nworld\n", "replaced\n")],
        "Found 2 occurrences of the text in mixed-endings.txt. The text must be unique. Please provide more context to make it unique.",
    )
}

fn lone_cr_not_merged() -> Result<(), String> {
    // Inserted text starting with LF after a kept lone CR, then a deletion between a kept lone CR and
    // a kept LF. The diffed (normalised) texts are "a\n\nB\nc" and "a\n\nc".
    expect_written("a\rb\nc", &[("b", "\nB")], "a\r\n\nB\nc")?;
    expect_written("a\rb\nc", &[("b", "")], "a\r\n\nc")?;
    let first = super::support::applied("a\rb\nc", "f.txt", &[("b", "\nB")])?;
    same(
        "diffed text",
        "a\n\nB\nc",
        first.applied.new_content.as_str(),
    )?;
    let second = super::support::applied("a\rb\nc", "f.txt", &[("b", "")])?;
    same("diffed text", "a\n\nc", second.applied.new_content.as_str())
}

fn inserted_cr_not_merged() -> Result<(), String> {
    let replacement = Replacement {
        match_index: 2,
        match_length: 1,
        new_text: "\r".to_string(),
    };
    let written = apply_replacements_to_original("a\rb\nc", &[replacement])?;
    same(
        "normalised written text",
        "a\n\n\nc",
        normalize_to_lf(written.as_str()).as_str(),
    )
}

fn random_mixed_endings() -> Result<(), String> {
    let mut random = Lcg::new(1);
    let endings = ["\n", "\r\n", "\r", ""];
    let words = ["w", "é", "日本", "😀", "x\u{2019}"];
    let new_texts = ["", "\n", "X\n", "\nY", "\r", "Z", "\r\n"];
    for run in 0..3000 {
        let mut original = String::new();
        for _ in 0..random.below(12) + 1 {
            original.push_str(random.pick(&words));
            original.push_str(format!("{}", random.below(100)).as_str());
            if random.below(5) == 0 {
                original.push_str("  ");
            }
            original.push_str(random.pick(&endings));
        }
        let normalized = normalize_to_lf(original.as_str());
        let chars: Vec<char> = normalized.chars().collect();
        let start = random.below(chars.len());
        let length = 1 + random.below(12);
        let mut old_text = String::new();
        for c in chars.iter().skip(start).take(length) {
            old_text.push(*c);
        }
        let edit = Edit::new(old_text.as_str(), random.pick(&new_texts));
        let Ok(applied) = apply_edits_to_normalized_content(normalized.as_str(), &[edit], "f.txt")
        else {
            continue; // duplicate, not found or no change
        };
        let written =
            apply_replacements_to_original(original.as_str(), applied.replacements.as_slice())?;
        let label = format!("run {run}: original {original:?}, old text {old_text:?}");
        same(
            label.as_str(),
            applied.new_content.as_str(),
            normalize_to_lf(written.as_str()).as_str(),
        )?;
    }
    Ok(())
}
