//! Checks for `read_output`, ported from Pi's `test/tools.test.ts` ("read tool") and
//! `test/read-streaming.test.ts`, with expected strings copied from them.

use crate::checks::read_rows::{LIMITS, NO, ROWS, TOTAL};
use crate::checks::util::{escape, fnv1a64, join_lines, same_text};
use crate::read_text::read_output;

const PATH: &str = "dir/file.txt";

fn read_ok(file_text: &str, offset: Option<i64>, limit: Option<i64>) -> Result<String, String> {
    read_output(file_text, PATH, offset, limit)
        .map_err(|error: String| format!("unexpected error: {error}"))
}

fn numbered(count: usize) -> String {
    join_lines(count, &|i: usize| format!("Line {}", i + 1))
}

pub fn check_read_fits_within_limits() -> Result<(), String> {
    // "should read file contents that fit within limits"
    let text = "Hello, world!\nLine 2\nLine 3";
    same_text("output", text, read_ok(text, None, None)?.as_str())
}

pub fn check_read_truncates_by_lines() -> Result<(), String> {
    // "should truncate files exceeding line limit"
    let expected = format!(
        "{}\n\n[Showing lines 1-2000 of 2500. Use offset=2001 to continue.]",
        numbered(2000)
    );
    same_text(
        "output",
        expected.as_str(),
        read_ok(numbered(2500).as_str(), None, None)?.as_str(),
    )
}

pub fn check_read_truncates_by_bytes() -> Result<(), String> {
    // "should truncate when byte limit exceeded" (Pi matches a pattern; 243 lines fit in 50KB)
    let make = |i: usize| format!("Line {}: {}", i + 1, "x".repeat(200));
    let expected = format!(
        "{}\n\n[Showing lines 1-243 of 500 (50.0KB limit). Use offset=244 to continue.]",
        join_lines(243, &make)
    );
    same_text(
        "output",
        expected.as_str(),
        read_ok(join_lines(500, &make).as_str(), None, None)?.as_str(),
    )
}

pub fn check_read_offset_and_limit() -> Result<(), String> {
    let text = numbered(100);
    // "should handle offset parameter"
    let expected = join_lines(50, &|i: usize| format!("Line {}", i + 51));
    same_text(
        "offset 51",
        expected.as_str(),
        read_ok(text.as_str(), Some(51), None)?.as_str(),
    )?;
    // "should handle limit parameter"
    let expected = format!(
        "{}\n\n[90 more lines in file. Use offset=11 to continue.]",
        numbered(10)
    );
    same_text(
        "limit 10",
        expected.as_str(),
        read_ok(text.as_str(), None, Some(10))?.as_str(),
    )?;
    // "should handle offset + limit together"
    let expected = format!(
        "{}\n\n[40 more lines in file. Use offset=61 to continue.]",
        join_lines(20, &|i: usize| format!("Line {}", i + 41))
    );
    same_text(
        "offset 41 limit 20",
        expected.as_str(),
        read_ok(text.as_str(), Some(41), Some(20))?.as_str(),
    )
}

pub fn check_read_offset_beyond_end() -> Result<(), String> {
    // "should show error when offset is beyond file length"
    match read_output("Line 1\nLine 2\nLine 3", PATH, Some(100), None) {
        Err(message) => same_text(
            "error",
            "Offset 100 is beyond end of file (3 lines total)",
            message.as_str(),
        ),
        Ok(text) => Err(format!("expected an error, got text \"{}\"", escape(&text))),
    }
}

pub fn check_read_first_line_too_large() -> Result<(), String> {
    let text = format!("{}\nsecond", "\u{e9}".repeat(25_601));
    let expected = "[Line 1 is 50.0KB, exceeds 50.0KB limit. Use bash: sed -n '1p' dir/file.txt | head -c 51200]";
    same_text(
        "first line",
        expected,
        read_ok(text.as_str(), None, None)?.as_str(),
    )?;
    same_text(
        "second line",
        "second",
        read_ok(text.as_str(), Some(2), None)?.as_str(),
    )?;
    // "reads a 200 MB line with a 64 MB heap": the notice for a 200 MB line.
    let big = "x".repeat(200 * 1024 * 1024);
    let expected =
        "[Line 1 is 200.0MB, exceeds 50.0KB limit. Use bash: sed -n '1p' big.log | head -c 51200]";
    let actual = read_output(big.as_str(), "big.log", None, None)
        .map_err(|error: String| format!("unexpected error: {error}"))?;
    same_text("200 MB line", expected, actual.as_str())
}

pub fn check_read_counts_trailing_newline_as_line() -> Result<(), String> {
    // split("\n") makes "a\nb\n" three lines, the last one empty.
    same_text("offset 3", "", read_ok("a\nb\n", Some(3), None)?.as_str())?;
    match read_output("a\nb\n", PATH, Some(4), None) {
        Err(message) => same_text(
            "offset 4",
            "Offset 4 is beyond end of file (3 lines total)",
            message.as_str(),
        ),
        Ok(text) => Err(format!(
            "offset 4: expected an error, got \"{}\"",
            escape(&text)
        )),
    }?;
    // "reads a local file up to its size when opened"
    let text = format!("head\n{}", "x".repeat(200_000));
    same_text(
        "limit 1",
        "head\n\n[1 more lines in file. Use offset=2 to continue.]",
        read_ok(text.as_str(), None, Some(1))?.as_str(),
    )
}

pub fn check_read_unusual_ranges() -> Result<(), String> {
    // read-streaming.test.ts "uses readFile ... for fractional or negative ranges": limit -1 selects
    // all lines but the last; offset 0 and negative offsets read from the start.
    let text = "one\ntwo\nthree\nfour";
    same_text(
        "limit -1",
        "one\ntwo\nthree\n\n[5 more lines in file. Use offset=0 to continue.]",
        read_ok(text, None, Some(-1))?.as_str(),
    )?;
    same_text(
        "offset 2 limit 1",
        "two\n\n[2 more lines in file. Use offset=3 to continue.]",
        read_ok(text, Some(2), Some(1))?.as_str(),
    )?;
    same_text(
        "limit 0",
        "\n\n[4 more lines in file. Use offset=1 to continue.]",
        read_ok(text, None, Some(0))?.as_str(),
    )?;
    same_text(
        "offset 3 limit -100",
        "\n\n[102 more lines in file. Use offset=-97 to continue.]",
        read_ok(text, Some(3), Some(-100))?.as_str(),
    )?;
    same_text("offset 0", text, read_ok(text, Some(0), None)?.as_str())?;
    same_text("offset -5", text, read_ok(text, Some(-5), None)?.as_str())?;
    same_text("empty file", "", read_ok("", None, None)?.as_str())?;
    same_text(
        "only newlines",
        "\n\n[2 more lines in file. Use offset=3 to continue.]",
        read_ok("\n\n\n", Some(2), Some(1))?.as_str(),
    )
}

pub fn check_read_extreme_arguments_do_not_panic() -> Result<(), String> {
    // Past 2^53 JavaScript loses precision, so these only have to be total and sensible.
    let text = "one\ntwo\nthree\nfour";
    let error = read_output(text, PATH, Some(i64::MAX), Some(i64::MAX))
        .err()
        .unwrap_or_default();
    same_text(
        "offset max",
        "Offset 9223372036854775807 is beyond end of file (4 lines total)",
        error.as_str(),
    )?;
    let error = read_output(text, PATH, Some(i64::MIN), None).err();
    if error.is_some() {
        return Err("offset min: expected the whole file, got an error".to_string());
    }
    same_text(
        "limit max",
        text,
        read_ok(text, Some(1), Some(i64::MAX))?.as_str(),
    )?;
    let limited = read_ok(text, Some(2), Some(i64::MIN))?;
    if !limited.starts_with("\n\n[") {
        return Err(format!(
            "limit min: expected only a notice, got \"{}\"",
            escape(&limited)
        ));
    }
    Ok(())
}

/// The texts of read-streaming.test.ts's `TEXT_CASES`, then the other files the read tests use.
pub fn text_case(case: usize) -> String {
    let fifty_kb = format!("{}y", join_lines(512, &|_i: usize| "y".repeat(99)));
    match case {
        0 => String::new(),
        1 => "alpha\nbeta\ngamma".to_string(),
        2 => "alpha\nbeta\n".to_string(),
        3 => "alpha\r\nbeta\r\n\r\ngamma\r\n".to_string(),
        4 => {
            "\u{FEFF}\u{e9}\u{20ac}\u{1F600}\n\u{f1}\u{10348}\u{5b57}\n\u{1F600}\u{1F600}\u{1F600}"
                .to_string()
        }
        5 => join_lines(2001, &|i: usize| format!("line {i}")),
        6 => format!(
            "{}\n\nmore",
            join_lines(2001, &|i: usize| format!("line {i}"))
        ),
        7 => format!("{}\nsecond", "\u{e9}".repeat(25_601)),
        8 => format!("a\nb\n{}\nc", "z".repeat(60 * 1024)),
        9 => format!("{fifty_kb}\n"),
        10 => format!("{fifty_kb}\n\nmore"),
        11 => join_lines(700, &|i: usize| {
            format!("{i} {}", "\u{20ac}\u{1F600}".repeat(13))
        }),
        12 => {
            let mut bytes: Vec<u8> = "a\u{e9}\u{20ac}\u{1F600}\n\u{1F600}b\u{10348}\n"
                .as_bytes()
                .to_vec();
            bytes.extend_from_slice(&[
                0x61, 0xc3, 0x0a, 0xe2, 0x82, 0x0a, 0xff, 0xfe, 0x80, 0xf0, 0x9f, 0x98, 0x0a, 0xed,
                0xa0, 0x80,
            ]);
            String::from_utf8_lossy(bytes.as_slice()).into_owned()
        }
        13 => "one\ntwo\nthree\nfour".to_string(),
        14 => "\n\n\n".to_string(),
        15 => numbered(2500),
        16 => join_lines(500, &|i: usize| {
            format!("Line {}: {}", i + 1, "x".repeat(200))
        }),
        _ => numbered(100),
    }
}

fn arg(value: i64, total: i64) -> Option<i64> {
    if value == NO {
        None
    } else if value == TOTAL {
        Some(total)
    } else {
        Some(value)
    }
}

pub fn check_read_matrix_matches_pi_reference() -> Result<(), String> {
    let mut texts: Vec<String> = Vec::new();
    for case in 0..18 {
        texts.push(text_case(case));
    }
    for &(case, offset, bytes, hash) in ROWS {
        let text = match texts.get(case) {
            Some(value) => value.as_str(),
            None => return Err(format!("row names unknown case {}", case)),
        };
        let mut total: i64 = 1;
        for b in text.bytes() {
            if b == b'\n' {
                total += 1;
            }
        }
        let mut parts: Vec<String> = Vec::new();
        for limit in LIMITS {
            let outcome = match read_output(text, PATH, arg(offset, total), arg(*limit, total)) {
                Ok(value) => format!("OK:{value}"),
                Err(message) => format!("ERR:{message}"),
            };
            parts.push(outcome);
        }
        let joined = parts.join("\u{0}");
        if joined.len() != bytes || fnv1a64(joined.as_str()) != hash {
            let mut detail = String::new();
            for (limit, part) in LIMITS.iter().zip(parts.iter()) {
                let start = part.len().saturating_sub(160);
                let mut cut = start;
                while !part.is_char_boundary(cut) {
                    cut += 1;
                }
                detail.push_str(&format!(
                    "\n  limit {limit}: {} bytes, ends \"{}\"",
                    part.len(),
                    escape(part.get(cut..).unwrap_or(""))
                ));
            }
            return Err(format!(
                "case {} offset {}: expected {} bytes hash 0x{:016x}, actual {} bytes hash 0x{:016x}{detail}",
                case,
                if offset == NO {
                    "none".to_string()
                } else {
                    offset.to_string()
                },
                bytes,
                hash,
                joined.len(),
                fnv1a64(joined.as_str()),
            ));
        }
    }
    Ok(())
}
