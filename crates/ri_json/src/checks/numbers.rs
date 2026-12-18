//! Checks for number grammar, number text and the numeric accessors.

use crate::checks::support::{collect, expect_error, expect_text, parse_ok};
use crate::{Json, to_string};

fn number(text: &str) -> Json {
    Json::Number(text.to_string())
}

fn expect_i64(text: &str, expected: Option<i64>) -> Result<(), String> {
    let actual = number(text).as_i64();
    if actual == expected {
        Ok(())
    } else {
        Err(format!(
            "as_i64({text}): expected {expected:?}, got {actual:?}"
        ))
    }
}

fn expect_u64(text: &str, expected: Option<u64>) -> Result<(), String> {
    let actual = number(text).as_u64();
    if actual == expected {
        Ok(())
    } else {
        Err(format!(
            "as_u64({text}): expected {expected:?}, got {actual:?}"
        ))
    }
}

fn expect_f64(text: &str, expected: Option<f64>) -> Result<(), String> {
    let actual = number(text).as_f64();
    let same = match (actual, expected) {
        (Some(a), Some(b)) => a == b && a.is_sign_negative() == b.is_sign_negative(),
        (None, None) => true,
        _ => false,
    };
    if same {
        Ok(())
    } else {
        Err(format!(
            "as_f64({text}): expected {expected:?}, got {actual:?}"
        ))
    }
}

pub fn check_as_i64() -> Result<(), String> {
    collect(vec![
        expect_i64("42", Some(42)),
        expect_i64("-7", Some(-7)),
        expect_i64("1e3", Some(1000)),
        expect_i64("5.0", Some(5)),
        expect_i64("1.5", None),
        expect_i64("9223372036854775807", Some(i64::MAX)),
        expect_i64("9223372036854775808", None),
        expect_i64("-9223372036854775808", Some(i64::MIN)),
        expect_i64("-9223372036854775809", None),
        expect_i64("1e400", None),
        expect_i64("0", Some(0)),
        expect_i64("-0", Some(0)),
        expect_i64("0e999999999999999999999", Some(0)),
        expect_i64("0.000", Some(0)),
        expect_i64("1E+2", Some(100)),
        expect_i64("150e-1", Some(15)),
        expect_i64("0.0001e4", Some(1)),
        expect_i64("12.340e2", Some(1234)),
        expect_i64("12.345e2", None),
        expect_i64("1e-1", None),
        expect_i64("1e-99999999999999999999", None),
        expect_i64("9.223372036854775807e18", Some(i64::MAX)),
        expect_i64("100000000000000000000", None),
        expect_i64("0.1e1", Some(1)),
    ])
}

pub fn check_as_u64_and_f64() -> Result<(), String> {
    collect(vec![
        expect_u64("42", Some(42)),
        expect_u64("-1", None),
        expect_u64("-0", Some(0)),
        expect_u64("18446744073709551615", Some(u64::MAX)),
        expect_u64("18446744073709551616", None),
        expect_u64("1.8446744073709551615e19", Some(u64::MAX)),
        expect_u64("2.5", None),
        expect_f64("0.5", Some(0.5)),
        expect_f64("-0.5", Some(-0.5)),
        expect_f64("-0", Some(-0.0)),
        expect_f64("1e3", Some(1000.0)),
        expect_f64("1e400", None),
        expect_f64("-1e400", None),
        expect_f64("1e-400", Some(0.0)),
        expect_f64("9007199254740993", Some(9007199254740992.0)),
        match Json::string("1").as_f64() {
            None => Ok(()),
            Some(v) => Err(format!("as_f64 on a string gave {v}")),
        },
    ])
}

/// Numbers keep their source text exactly, whatever their size.
pub fn check_number_text_is_kept() -> Result<(), String> {
    let texts: &[&str] = &[
        "0",
        "-0",
        "12",
        "-0.5",
        "1e9",
        "1E9",
        "1e+9",
        "1.000",
        "123456789012345678901234567890",
        "1.5e-9999",
        "0.1",
        "-123.456e-789",
    ];
    let mut results: Vec<Result<(), String>> = Vec::new();
    for text in texts {
        let text: &str = text;
        let doc = format!("[{text}]");
        results.push(match parse_ok(doc.as_bytes()) {
            Ok(value) => expect_text(text, to_string(&value).as_str(), doc.as_str()),
            Err(e) => Err(e),
        });
    }
    collect(results)
}

pub fn check_rejects_bad_numbers() -> Result<(), String> {
    collect(vec![
        expect_error(b"01", "unexpected characters after the value", 1),
        expect_error(b"-01", "unexpected characters after the value", 2),
        expect_error(b"00", "unexpected characters after the value", 1),
        expect_error(b"+1", "expected a value", 0),
        expect_error(b".5", "expected a value", 0),
        expect_error(b"1.", "invalid number", 2),
        expect_error(b"-", "invalid number", 1),
        expect_error(b"-a", "invalid number", 1),
        expect_error(b"1e", "invalid number", 2),
        expect_error(b"1e+", "invalid number", 3),
        expect_error(b"1E-x", "invalid number", 3),
        expect_error(b"0x10", "unexpected characters after the value", 1),
        expect_error(b"1_000", "unexpected characters after the value", 1),
        expect_error(b"NaN", "expected a value", 0),
        expect_error(b"Infinity", "expected a value", 0),
        expect_error(b"-Infinity", "invalid number", 1),
    ])
}

pub fn check_number_constructors() -> Result<(), String> {
    let mut results: Vec<Result<(), String>> = vec![
        expect_text(
            "int min",
            to_string(&Json::int(i64::MIN)).as_str(),
            "-9223372036854775808",
        ),
        expect_text(
            "uint max",
            to_string(&Json::uint(u64::MAX)).as_str(),
            "18446744073709551615",
        ),
        expect_text("int zero", to_string(&Json::int(0)).as_str(), "0"),
    ];
    let good_texts: &[&str] = &["0.7", "-1e-3", "42"];
    for good in good_texts {
        let good: &str = good;
        results.push(match Json::number(good) {
            Some(value) => expect_text("number()", to_string(&value).as_str(), good),
            None => Err(format!("Json::number({good:?}) refused a valid number")),
        });
    }
    let bad_texts: &[&str] = &["", "01", "1.", "+1", " 1", "1 ", "NaN", "0x1", "--1"];
    for bad in bad_texts {
        let bad: &str = bad;
        if let Some(value) = Json::number(bad) {
            results.push(Err(format!("Json::number({bad:?}) accepted {value:?}")));
        }
    }
    collect(results)
}
