//! Checks for `truncate_head`. Expected values come from Pi's tests (`test/tools.test.ts`,
//! `test/read-streaming.test.ts`) where they exist, and otherwise from Pi's `truncate.ts`
//! re-implemented in Node.

use crate::checks::expect::{Expect, head};
use crate::checks::util::{join_lines, same_usize};
use crate::truncate::{DEFAULT_MAX_BYTES, DEFAULT_MAX_LINES, GREP_MAX_LINE_LENGTH};

const L: usize = DEFAULT_MAX_LINES;
const B: usize = DEFAULT_MAX_BYTES;

pub fn check_constants_match_pi() -> Result<(), String> {
    same_usize("DEFAULT_MAX_LINES", 2000, DEFAULT_MAX_LINES)?;
    same_usize("DEFAULT_MAX_BYTES", 50 * 1024, DEFAULT_MAX_BYTES)?;
    same_usize("GREP_MAX_LINE_LENGTH", 500, GREP_MAX_LINE_LENGTH)
}

pub fn check_head_keeps_fitting_text() -> Result<(), String> {
    let text = "Hello, world!\nLine 2\nLine 3";
    let e = Expect {
        content: text,
        truncated: false,
        by: "null",
        total_lines: 3,
        total_bytes: 27,
        output_lines: 3,
        output_bytes: 27,
        partial: false,
        first_exceeds: false,
    };
    head("fits", text, L, B, &e)?;
    // The trailing newline is kept in untruncated content but is not a line.
    let e = Expect {
        content: "a\nb\n",
        truncated: false,
        by: "null",
        total_lines: 2,
        total_bytes: 4,
        output_lines: 2,
        output_bytes: 4,
        partial: false,
        first_exceeds: false,
    };
    head("trailing newline", "a\nb\n", L, B, &e)
}

pub fn check_head_truncates_by_lines() -> Result<(), String> {
    // tools.test.ts "should truncate files exceeding line limit"
    let text = join_lines(2500, &|i: usize| format!("Line {}", i + 1));
    let kept = join_lines(2000, &|i: usize| format!("Line {}", i + 1));
    let e = Expect {
        content: kept.as_str(),
        truncated: true,
        by: "lines",
        total_lines: 2500,
        total_bytes: 23_892,
        output_lines: 2000,
        output_bytes: 18_892,
        partial: false,
        first_exceeds: false,
    };
    head("2500 lines", text.as_str(), L, B, &e)?;
    let e = Expect {
        content: "a\n",
        truncated: true,
        by: "lines",
        total_lines: 3,
        total_bytes: 4,
        output_lines: 2,
        output_bytes: 2,
        partial: false,
        first_exceeds: false,
    };
    head("empty second line", "a\n\nb", 2, B, &e)
}

pub fn check_head_truncates_by_bytes() -> Result<(), String> {
    // tools.test.ts "should truncate when byte limit exceeded"
    let make = |i: usize| format!("Line {}: {}", i + 1, "x".repeat(200));
    let text = join_lines(500, &make);
    let kept = join_lines(243, &make);
    let e = Expect {
        content: kept.as_str(),
        truncated: true,
        by: "bytes",
        total_lines: 500,
        total_bytes: 105_391,
        output_lines: 243,
        output_bytes: 51_164,
        partial: false,
        first_exceeds: false,
    };
    head("500 long lines", text.as_str(), L, B, &e)?;
    let e = Expect {
        content: "ab",
        truncated: true,
        by: "bytes",
        total_lines: 2,
        total_bytes: 6,
        output_lines: 1,
        output_bytes: 2,
        partial: false,
        first_exceeds: false,
    };
    head("small", "ab\ncd\n", L, 4, &e)
}

pub fn check_head_first_line_exceeds_limit() -> Result<(), String> {
    // read-streaming.test.ts "first line over 50KB": 25601 two-byte characters.
    let text = format!("{}\nsecond", "\u{e9}".repeat(25_601));
    let e = Expect {
        content: "",
        truncated: true,
        by: "bytes",
        total_lines: 2,
        total_bytes: 51_209,
        output_lines: 0,
        output_bytes: 0,
        partial: false,
        first_exceeds: true,
    };
    head("first line over 50KB", text.as_str(), L, B, &e)
}

pub fn check_head_reports_lines_when_only_final_newline_overflows() -> Result<(), String> {
    // Pi starts with "lines" and keeps it when every line fits; the newline alone broke the limit.
    let e = Expect {
        content: "abc",
        truncated: true,
        by: "lines",
        total_lines: 1,
        total_bytes: 4,
        output_lines: 1,
        output_bytes: 3,
        partial: false,
        first_exceeds: false,
    };
    head("abc newline", "abc\n", L, 3, &e)?;
    let e = Expect {
        content: "",
        truncated: true,
        by: "lines",
        total_lines: 1,
        total_bytes: 1,
        output_lines: 1,
        output_bytes: 0,
        partial: false,
        first_exceeds: false,
    };
    head("lone newline", "\n", L, 0, &e)
}

pub fn check_head_zero_limits() -> Result<(), String> {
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
    head("empty", "", 0, 0, &e)?;
    let e = Expect {
        content: "",
        truncated: true,
        by: "lines",
        total_lines: 3,
        total_bytes: 3,
        output_lines: 0,
        output_bytes: 0,
        partial: false,
        first_exceeds: false,
    };
    head("newlines", "\n\n\n", 0, 0, &e)
}
