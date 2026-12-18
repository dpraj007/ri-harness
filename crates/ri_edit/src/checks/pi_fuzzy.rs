//! Ported from Pi's packages/coding-agent/test/tools.test.ts, `describe("edit tool fuzzy matching")`.
//! Pi is MIT licensed, Copyright (c) 2026 Earendil Inc. Where Pi only checks `toContain`, the whole
//! written text is checked here.

use super::support::{expect_error, expect_written};

pub(super) const NAMES: &[&str] = &[
    "pi_fuzzy_trailing_whitespace_stripped",
    "pi_fuzzy_fullwidth_chinese_punctuation",
    "pi_fuzzy_compatibility_equivalent_forms",
    "pi_fuzzy_smart_single_quotes",
    "pi_fuzzy_smart_double_quotes",
    "pi_fuzzy_unicode_dashes",
    "pi_fuzzy_non_breaking_space",
    "pi_fuzzy_prefers_exact_match",
    "pi_fuzzy_still_fails_when_not_found",
    "pi_fuzzy_detects_duplicates_after_normalization",
    "pi_fuzzy_multi_edit",
    "pi_fuzzy_preserves_correct_occurrence",
    "pi_fuzzy_preserves_untouched_lines_multi_edit",
];

pub(super) fn run(name: &str) -> Option<Result<(), String>> {
    match name {
        "pi_fuzzy_trailing_whitespace_stripped" => Some(trailing_whitespace()),
        "pi_fuzzy_fullwidth_chinese_punctuation" => Some(fullwidth_chinese_punctuation()),
        "pi_fuzzy_compatibility_equivalent_forms" => Some(compatibility_forms()),
        "pi_fuzzy_smart_single_quotes" => Some(smart_single_quotes()),
        "pi_fuzzy_smart_double_quotes" => Some(smart_double_quotes()),
        "pi_fuzzy_unicode_dashes" => Some(unicode_dashes()),
        "pi_fuzzy_non_breaking_space" => Some(non_breaking_space()),
        "pi_fuzzy_prefers_exact_match" => Some(prefers_exact_match()),
        "pi_fuzzy_still_fails_when_not_found" => Some(still_fails_when_not_found()),
        "pi_fuzzy_detects_duplicates_after_normalization" => Some(duplicates_after_normalization()),
        "pi_fuzzy_multi_edit" => Some(multi_edit()),
        "pi_fuzzy_preserves_correct_occurrence" => Some(preserves_correct_occurrence()),
        "pi_fuzzy_preserves_untouched_lines_multi_edit" => Some(preserves_untouched_lines()),
        _ => None,
    }
}

fn trailing_whitespace() -> Result<(), String> {
    expect_written(
        "line one   \nline two  \nline three\n",
        &[("line one\nline two\n", "replaced\n")],
        "replaced\nline three\n",
    )
}

fn fullwidth_chinese_punctuation() -> Result<(), String> {
    expect_written(
        "你好，世界\n你好（世界）\n",
        &[("你好,世界\n你好(世界)\n", "你好，pi\n你好(pi)\n")],
        "你好，pi\n你好(pi)\n",
    )
}

fn compatibility_forms() -> Result<(), String> {
    expect_written(
        "ＡＢＣ１２３\ncafe\u{0301}\n",
        &[("ABC123\ncafé\n", "XYZ789\ncoffee\n")],
        "XYZ789\ncoffee\n",
    )
}

fn smart_single_quotes() -> Result<(), String> {
    expect_written(
        "console.log(\u{2018}hello\u{2019});\n",
        &[("console.log('hello');", "console.log('world');")],
        "console.log('world');\n",
    )
}

fn smart_double_quotes() -> Result<(), String> {
    expect_written(
        "const msg = \u{201C}Hello World\u{201D};\n",
        &[("const msg = \"Hello World\";", "const msg = \"Goodbye\";")],
        "const msg = \"Goodbye\";\n",
    )
}

fn unicode_dashes() -> Result<(), String> {
    expect_written(
        "range: 1\u{2013}5\nbreak\u{2014}here\n",
        &[("range: 1-5\nbreak-here", "range: 10-50\nbreak--here")],
        "range: 10-50\nbreak--here\n",
    )
}

fn non_breaking_space() -> Result<(), String> {
    expect_written(
        "hello\u{00A0}world\n",
        &[("hello world", "hello universe")],
        "hello universe\n",
    )
}

fn prefers_exact_match() -> Result<(), String> {
    expect_written(
        "const x = 'exact';\nconst y = 'other';\n",
        &[("const x = 'exact';", "const x = 'changed';")],
        "const x = 'changed';\nconst y = 'other';\n",
    )
}

fn still_fails_when_not_found() -> Result<(), String> {
    expect_error(
        "completely different content\n",
        "no-match.txt",
        &[("this does not exist", "replacement")],
        "Could not find the exact text in no-match.txt. The old text must match exactly including all whitespace and newlines.",
    )
}

fn duplicates_after_normalization() -> Result<(), String> {
    expect_error(
        "hello world   \nhello world\n",
        "fuzzy-dups.txt",
        &[("hello world", "replaced")],
        "Found 2 occurrences of the text in fuzzy-dups.txt. The text must be unique. Please provide more context to make it unique.",
    )
}

fn multi_edit() -> Result<(), String> {
    expect_written(
        "console.log(\u{2018}hello\u{2019});\nhello\u{00A0}world\n",
        &[
            ("console.log('hello');\n", "console.log('world');\n"),
            ("hello world\n", "hello universe\n"),
        ],
        "console.log('world');\nhello universe\n",
    )
}

fn preserves_correct_occurrence() -> Result<(), String> {
    expect_written(
        "replace me   \nafter   \n",
        &[("replace me\n", "after\n")],
        "after\nafter   \n",
    )
}

fn preserves_untouched_lines() -> Result<(), String> {
    let original = "keep before  \nfirst target  \nfirst after\nkeep middle   \nsecond target  \nsecond after\nkeep after  \n";
    let expected = "keep before  \nFIRST\nFIRST2\nkeep middle   \nSECOND\nSECOND2\nkeep after  \n";
    expect_written(
        original,
        &[
            ("first target\nfirst after", "FIRST\nFIRST2"),
            ("second target\nsecond after", "SECOND\nSECOND2"),
        ],
        expected,
    )
}
