//! JavaScript compatibility helpers: number formatting and `JSON.parse` error texts.

use crate::checks::support::{expect_eq, expect_text};
use crate::js::json::js_parse;
use crate::js::number::{format_js_number, js_to_number, normalize_json_number};

pub const NAMES: &[&str] = &[
    "js_number_formatting",
    "js_number_parsing",
    "js_json_parse_errors",
];

pub fn run(name: &str) -> Option<Result<(), String>> {
    let result = match name {
        "js_number_formatting" => check_number_formatting(),
        "js_number_parsing" => check_number_parsing(),
        "js_json_parse_errors" => check_json_parse_errors(),
        _ => return None,
    };
    Some(result)
}

fn check_number_formatting() -> Result<(), String> {
    let cases: Vec<(f64, &str)> = vec![
        (0.0, "0"),
        (-0.0, "0"),
        (1.0, "1"),
        (0.1, "0.1"),
        (1.5e-7, "1.5e-7"),
        (0.000001, "0.000001"),
        (1e21, "1e+21"),
        (123456789012345680000.0, "123456789012345680000"),
        (-2.5, "-2.5"),
        (1.0 / 3.0, "0.3333333333333333"),
    ];
    for (value, text) in cases {
        expect_eq(text, &text.to_string(), &format_js_number(value))?;
    }
    let normalized: Vec<Option<String>> = ["1.0", "1e2", "-0", "0.50", "1E-7", "1e400"]
        .iter()
        .map(|t: &&str| normalize_json_number(t))
        .collect();
    let expected: Vec<Option<String>> = vec![
        Some(String::from("1")),
        Some(String::from("100")),
        Some(String::from("0")),
        Some(String::from("0.5")),
        Some(String::from("1e-7")),
        None,
    ];
    expect_eq("normalized", &expected, &normalized)
}

fn check_number_parsing() -> Result<(), String> {
    let cases: Vec<(&str, Option<f64>)> = vec![
        ("42", Some(42.0)),
        ("  42\n", Some(42.0)),
        ("", Some(0.0)),
        ("0x1F", Some(31.0)),
        ("0b11", Some(3.0)),
        ("1e3", Some(1000.0)),
        (".5", Some(0.5)),
        ("5.", Some(5.0)),
        ("-Infinity", Some(f64::NEG_INFINITY)),
        ("12px", None),
        ("1_000", None),
        ("--1", None),
    ];
    for (text, expected) in cases {
        expect_eq(text, &expected, &js_to_number(text))?;
    }
    Ok(())
}

fn check_json_parse_errors() -> Result<(), String> {
    let cases: Vec<(&str, &str)> = vec![
        ("", "Unexpected end of JSON input"),
        (
            "{",
            "Expected property name or '}' in JSON at position 1 (line 1 column 2)",
        ),
        ("[1,]", "Unexpected token ']', \"[1,]\" is not valid JSON"),
        (
            "{\"a\":1}x",
            "Unexpected non-whitespace character after JSON at position 7 (line 1 column 8)",
        ),
        ("nope", "Unexpected token 'o', \"nope\" is not valid JSON"),
        (
            "\"abc",
            "Unterminated string in JSON at position 4 (line 1 column 5)",
        ),
        (
            "-",
            "No number after minus sign in JSON at position 1 (line 1 column 2)",
        ),
    ];
    for (text, expected) in cases {
        match js_parse(text) {
            Ok(value) => return Err(format!("{text:?} parsed as {}", ri_json::to_string(&value))),
            Err(message) => expect_text(text, expected, message.as_str())?,
        }
    }
    Ok(())
}
