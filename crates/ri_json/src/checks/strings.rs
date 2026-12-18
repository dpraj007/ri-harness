//! Checks for string escapes, surrogates, UTF-8 handling and large strings.

use crate::checks::support::{collect, expect_error, expect_parsed_string, expect_text, parse_ok};
use crate::{Json, to_string, write_escaped};

pub fn check_decodes_each_escape() -> Result<(), String> {
    collect(vec![
        expect_parsed_string(r#""\"""#, "\""),
        expect_parsed_string(r#""\\""#, "\\"),
        expect_parsed_string(r#""\/""#, "/"),
        expect_parsed_string(r#""\b""#, "\u{8}"),
        expect_parsed_string(r#""\f""#, "\u{c}"),
        expect_parsed_string(r#""\n""#, "\n"),
        expect_parsed_string(r#""\r""#, "\r"),
        expect_parsed_string(r#""\t""#, "\t"),
        expect_parsed_string(
            r#""\u0041\u00e9\u00E9\u4e2d\u0000""#,
            "A\u{e9}\u{e9}\u{4e2d}\u{0}",
        ),
        expect_parsed_string(r#""a\nb\tc\\d""#, "a\nb\tc\\d"),
        expect_parsed_string("\"plain \u{e9} \u{1F600}\"", "plain \u{e9} \u{1F600}"),
        expect_parsed_string(r#""""#, ""),
    ])
}

fn escaped(s: &str) -> String {
    let mut out = String::new();
    write_escaped(&mut out, s);
    out
}

/// Every escape `JSON.stringify` writes, and the characters it leaves raw.
pub fn check_writes_each_escape() -> Result<(), String> {
    let mut results: Vec<Result<(), String>> = vec![
        expect_text("quote", escaped("\"").as_str(), r#""\"""#),
        expect_text("backslash", escaped("\\").as_str(), r#""\\""#),
        expect_text("slash stays raw", escaped("/").as_str(), r#""/""#),
        expect_text(
            "short escapes",
            escaped("\u{8}\u{c}\n\r\t").as_str(),
            r#""\b\f\n\r\t""#,
        ),
        expect_text("NUL", escaped("\u{0}").as_str(), r#""\u0000""#),
        expect_text(
            "lowercase hex",
            escaped("\u{1}\u{b}\u{1a}\u{1f}").as_str(),
            r#""\u0001\u000b\u001a\u001f""#,
        ),
        expect_text(
            "DEL, U+2028, U+2029 and non-ASCII stay raw",
            escaped("\u{7f}\u{2028}\u{2029}\u{e9}\u{1F600}").as_str(),
            "\"\u{7f}\u{2028}\u{2029}\u{e9}\u{1F600}\"",
        ),
        expect_text(
            "runs around escapes",
            escaped("ab\"cd\ne").as_str(),
            r#""ab\"cd\ne""#,
        ),
        expect_text("empty", escaped("").as_str(), r#""""#),
    ];
    // Every control character goes out as an escape and comes back unchanged.
    for code in 0u32..0x20 {
        let Some(c) = char::from_u32(code) else {
            continue;
        };
        let text = c.to_string();
        let out = escaped(text.as_str());
        let expected_len = if matches!(code, 0x08 | 0x09 | 0x0A | 0x0C | 0x0D) {
            4
        } else {
            8
        };
        if out.len() != expected_len {
            results.push(Err(format!("U+{code:04X} written as {out:?}")));
        }
        results.push(expect_parsed_string(out.as_str(), text.as_str()));
    }
    collect(results)
}

pub fn check_surrogate_pairs() -> Result<(), String> {
    collect(vec![
        expect_parsed_string(r#""\uD83D\uDE00""#, "\u{1F600}"),
        expect_parsed_string(r#""\ud83d\ude00""#, "\u{1F600}"),
        expect_parsed_string(r#""\uD800\uDC00""#, "\u{10000}"),
        expect_parsed_string(r#""\uDBFF\uDFFF""#, "\u{10FFFF}"),
        expect_parsed_string(r#""x\uD834\uDD1Ey""#, "x\u{1D11E}y"),
    ])
}

pub fn check_lone_surrogates_become_replacement() -> Result<(), String> {
    collect(vec![
        expect_parsed_string(r#""\uD800""#, "\u{FFFD}"),
        expect_parsed_string(r#""\uDC00""#, "\u{FFFD}"),
        expect_parsed_string(r#""\uD800x""#, "\u{FFFD}x"),
        expect_parsed_string(r#""\uD800\uD800""#, "\u{FFFD}\u{FFFD}"),
        expect_parsed_string(r#""\uD800\uD83D\uDE00""#, "\u{FFFD}\u{1F600}"),
        expect_parsed_string(r#""\uD800\u0041""#, "\u{FFFD}A"),
        expect_parsed_string(r#""\uD800\n""#, "\u{FFFD}\n"),
        expect_parsed_string(r#""\uDE00\uD83D""#, "\u{FFFD}\u{FFFD}"),
        // A broken escape after a high surrogate is still an error.
        expect_error(br#""\uD800\u12""#, "invalid \\u escape", 11),
        expect_error(br#""\uD800\x""#, "invalid escape", 8),
    ])
}

pub fn check_rejects_bad_strings() -> Result<(), String> {
    collect(vec![
        expect_error(b"\"a\tb\"", "control character in string", 2),
        expect_error(b"\"a\nb\"", "control character in string", 2),
        expect_error(b"\"\x00\"", "control character in string", 1),
        expect_error(b"\"\x1f\"", "control character in string", 1),
        expect_error(br#""\a""#, "invalid escape", 2),
        expect_error(br#""\U0041""#, "invalid escape", 2),
        expect_error(br#""\x41""#, "invalid escape", 2),
        expect_error(br#""\'""#, "invalid escape", 2),
        expect_error(br#""\u00G0""#, "invalid \\u escape", 5),
        expect_error(br#""\u004""#, "invalid \\u escape", 6),
        expect_error(b"\"\\u00", "unterminated string", 5),
        expect_error(b"\"\\", "unterminated string", 2),
        expect_error(b"\"abc", "unterminated string", 4),
        expect_error(b"[\"a\xffb\"]", "invalid UTF-8", 3),
        expect_error(b"\"\xc0\xaf\"", "invalid UTF-8", 1),
        expect_error(b"\"\xed\xa0\x80\"", "invalid UTF-8", 1),
        expect_error(b"\"ab\xe2\x82\"", "invalid UTF-8", 3),
        expect_error(b"\"\xf4\x90\x80\x80\"", "invalid UTF-8", 1),
        expect_error(b"\xe9", "expected a value", 0),
        expect_error(b"[1]\xe9", "unexpected characters after the value", 3),
    ])
}

/// A 1 MB string with escapes and multi-byte characters spread through it.
pub fn check_large_string_round_trip() -> Result<(), String> {
    let pattern = "plain ascii text, \"quoted\", back\\slash, tab\there, \u{e9}\u{4e2d}\u{1F600}\n";
    let mut big = String::with_capacity(1_100_000);
    while big.len() < 1_000_000 {
        big.push_str(pattern);
    }
    let value = Json::String(big.clone());
    let text = to_string(&value);
    let back = parse_ok(text.as_bytes())?;
    if back.as_str() != Some(big.as_str()) {
        return Err(format!(
            "1 MB string changed in a round trip ({} bytes written)",
            text.len()
        ));
    }
    let plain = "x".repeat(1 << 20);
    let quoted = format!("\"{plain}\"");
    let parsed = parse_ok(quoted.as_bytes())?;
    let parsed_len: usize = parsed.as_str().map(|s: &str| s.len()).unwrap_or(0);
    if parsed_len != plain.len() {
        return Err("1 MiB plain string did not parse to the same length".to_string());
    }
    Ok(())
}
