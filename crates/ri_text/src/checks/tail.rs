//! Checks for `truncate_tail`. Expected values come from Pi's tests (`test/tools.test.ts`, issues
//! #12062 and #12350) where they exist, and otherwise from Pi's `truncate.ts` re-implemented in Node.

use crate::checks::expect::{Expect, tail};
use crate::checks::util::join_lines;
use crate::truncate::{DEFAULT_MAX_BYTES, DEFAULT_MAX_LINES};

const L: usize = DEFAULT_MAX_LINES;
const B: usize = DEFAULT_MAX_BYTES;

pub fn check_tail_truncates_by_lines() -> Result<(), String> {
    // tools.test.ts "should not count a trailing newline as an extra truncated bash output line"
    let make = |i: usize| format!("line-{:04}", i + 1);
    let text = format!("{}\n", join_lines(4000, &make));
    let kept = join_lines(2000, &|i: usize| format!("line-{:04}", i + 2001));
    let e = Expect {
        content: kept.as_str(),
        truncated: true,
        by: "lines",
        total_lines: 4000,
        total_bytes: 40_000,
        output_lines: 2000,
        output_bytes: 19_999,
        partial: false,
        first_exceeds: false,
    };
    tail("4000 lines", text.as_str(), L, B, &e)?;
    let e = Expect {
        content: "\nb",
        truncated: true,
        by: "lines",
        total_lines: 3,
        total_bytes: 4,
        output_lines: 2,
        output_bytes: 2,
        partial: false,
        first_exceeds: false,
    };
    tail("empty middle line", "a\n\nb", 2, B, &e)
}

pub fn check_tail_truncates_by_bytes() -> Result<(), String> {
    let line = "x".repeat(100);
    let text = format!("{}\n", join_lines(1000, &|_i: usize| line.clone()));
    let kept = join_lines(506, &|_i: usize| line.clone());
    let e = Expect {
        content: kept.as_str(),
        truncated: true,
        by: "bytes",
        total_lines: 1000,
        total_bytes: 101_000,
        output_lines: 506,
        output_bytes: 51_105,
        partial: false,
        first_exceeds: false,
    };
    tail("1000 lines of 100", text.as_str(), L, B, &e)?;
    let e = Expect {
        content: "cd",
        truncated: true,
        by: "bytes",
        total_lines: 2,
        total_bytes: 6,
        output_lines: 1,
        output_bytes: 2,
        partial: false,
        first_exceeds: false,
    };
    tail("small", "ab\ncd\n", L, 4, &e)?;
    let e = Expect {
        content: "ab\ncd",
        truncated: true,
        by: "lines",
        total_lines: 2,
        total_bytes: 6,
        output_lines: 2,
        output_bytes: 5,
        partial: false,
        first_exceeds: false,
    };
    tail("all lines fit", "ab\ncd\n", L, 5, &e)
}

pub fn check_tail_partial_line_cuts_on_char_boundary() -> Result<(), String> {
    // 30000 three-byte characters: 51200 bytes from the end falls inside a character, so the cut moves
    // forward to keep 17066 whole characters (51198 bytes).
    let text = "\u{20ac}".repeat(30_000);
    let kept = "\u{20ac}".repeat(17_066);
    let e = Expect {
        content: kept.as_str(),
        truncated: true,
        by: "bytes",
        total_lines: 1,
        total_bytes: 90_000,
        output_lines: 1,
        output_bytes: 51_198,
        partial: true,
        first_exceeds: false,
    };
    tail("euro line", text.as_str(), L, B, &e)?;
    let e = Expect {
        content: "\u{e9}",
        truncated: true,
        by: "bytes",
        total_lines: 1,
        total_bytes: 6,
        output_lines: 1,
        output_bytes: 2,
        partial: true,
        first_exceeds: false,
    };
    tail("three e-acute", "\u{e9}\u{e9}\u{e9}", L, 3, &e)?;
    let e = Expect {
        content: "",
        truncated: true,
        by: "bytes",
        total_lines: 1,
        total_bytes: 3,
        output_lines: 1,
        output_bytes: 0,
        partial: true,
        first_exceeds: false,
    };
    tail("zero bytes", "abc", L, 0, &e)
}

pub fn check_tail_partial_line_before_blank_lines() -> Result<(), String> {
    // #12350: an over-long line followed only by blank lines keeps its end.
    let e = Expect {
        content: "f\n ",
        truncated: true,
        by: "bytes",
        total_lines: 2,
        total_bytes: 9,
        output_lines: 2,
        output_bytes: 3,
        partial: true,
        first_exceeds: false,
    };
    tail("one space", "abcdef\n \n", L, 3, &e)?;
    // No room left after the blank line and its separator: no partial line.
    let e = Expect {
        content: "  ",
        truncated: true,
        by: "bytes",
        total_lines: 2,
        total_bytes: 10,
        output_lines: 1,
        output_bytes: 2,
        partial: false,
        first_exceeds: false,
    };
    tail("two spaces", "abcdef\n  \n", L, 3, &e)?;
    let e = Expect {
        content: "",
        truncated: true,
        by: "bytes",
        total_lines: 2,
        total_bytes: 3,
        output_lines: 1,
        output_bytes: 0,
        partial: false,
        first_exceeds: false,
    };
    tail("blank line too long", " \n\n", L, 1, &e)?;
    let e = Expect {
        content: "",
        truncated: true,
        by: "bytes",
        total_lines: 3,
        total_bytes: 6,
        output_lines: 1,
        output_bytes: 0,
        partial: false,
        first_exceeds: false,
    };
    tail("negative room", "abc\n\n\n", L, 0, &e)
}

pub fn check_tail_no_partial_after_text_line() -> Result<(), String> {
    let text = format!("{}\nabc", "x".repeat(60_000));
    let e = Expect {
        content: "abc",
        truncated: true,
        by: "bytes",
        total_lines: 2,
        total_bytes: 60_004,
        output_lines: 1,
        output_bytes: 3,
        partial: false,
        first_exceeds: false,
    };
    tail("text after long line", text.as_str(), L, B, &e)
}

pub fn check_tail_blank_follows_javascript_trim() -> Result<(), String> {
    let long = "y".repeat(60_000);
    // U+00A0 and U+FEFF are blank to JavaScript's trim(), so the long line's end is kept.
    let text = format!("{long}\n\u{a0}");
    let kept = format!("{}\n\u{a0}", "y".repeat(51_197));
    let e = Expect {
        content: kept.as_str(),
        truncated: true,
        by: "bytes",
        total_lines: 2,
        total_bytes: 60_003,
        output_lines: 2,
        output_bytes: 51_200,
        partial: true,
        first_exceeds: false,
    };
    tail("NBSP", text.as_str(), L, B, &e)?;
    let text = format!("{long}\n\u{feff}");
    let kept = format!("{}\n\u{feff}", "y".repeat(51_196));
    let e = Expect {
        content: kept.as_str(),
        truncated: true,
        by: "bytes",
        total_lines: 2,
        total_bytes: 60_004,
        output_lines: 2,
        output_bytes: 51_200,
        partial: true,
        first_exceeds: false,
    };
    tail("ZWNBSP", text.as_str(), L, B, &e)?;
    // U+0085 is whitespace to Rust but not to JavaScript: no partial line.
    let text = format!("{long}\n\u{85}");
    let e = Expect {
        content: "\u{85}",
        truncated: true,
        by: "bytes",
        total_lines: 2,
        total_bytes: 60_003,
        output_lines: 1,
        output_bytes: 2,
        partial: false,
        first_exceeds: false,
    };
    tail("NEL", text.as_str(), L, B, &e)
}

pub fn check_tail_line_limit_wins_after_partial() -> Result<(), String> {
    // Pi re-labels the result "lines" whenever the line count reached max_lines, even for a partial line.
    let text = "x".repeat(100);
    let e = Expect {
        content: "xxxxxxxxxx",
        truncated: true,
        by: "lines",
        total_lines: 1,
        total_bytes: 100,
        output_lines: 1,
        output_bytes: 10,
        partial: true,
        first_exceeds: false,
    };
    tail("partial, max one line", text.as_str(), 1, 10, &e)?;
    let text = format!("{}\nab", "x".repeat(100));
    let e = Expect {
        content: "ab",
        truncated: true,
        by: "lines",
        total_lines: 2,
        total_bytes: 103,
        output_lines: 1,
        output_bytes: 2,
        partial: false,
        first_exceeds: false,
    };
    tail("max one line", text.as_str(), 1, 10, &e)
}

pub fn check_tail_zero_limits() -> Result<(), String> {
    let e = Expect {
        content: "",
        truncated: false,
        by: "null",
        total_lines: 0,
        total_bytes: 0,
        output_lines: 0,
        output_bytes: 0,
        partial: false,
        first_exceeds: false,
    };
    tail("empty", "", 0, 0, &e)?;
    let e = Expect {
        content: "",
        truncated: true,
        by: "lines",
        total_lines: 2,
        total_bytes: 2,
        output_lines: 0,
        output_bytes: 0,
        partial: false,
        first_exceeds: false,
    };
    tail("newlines", "\n\n", 0, 0, &e)
}
