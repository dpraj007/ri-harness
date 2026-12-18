//! Checks over the JSONTestSuite parsing cases.

use crate::checks::suite_data::cases;
use crate::checks::support::show;
use crate::{Json, parse, to_string};

/// The `i_` cases this parser accepts: numbers of any magnitude (the text is kept) and `\u` escapes of
/// lone or misordered surrogates (decoded as U+FFFD). Every other `i_` case is rejected: raw invalid
/// UTF-8, UTF-16 input, a byte order mark, and 500 nested arrays (past `MAX_DEPTH`).
const ACCEPTED_I_CASES: &[&str] = &[
    "i_number_double_huge_neg_exp.json",
    "i_number_huge_exp.json",
    "i_number_neg_int_huge_exp.json",
    "i_number_pos_double_huge_exp.json",
    "i_number_real_neg_overflow.json",
    "i_number_real_pos_overflow.json",
    "i_number_real_underflow.json",
    "i_number_too_big_neg_int.json",
    "i_number_too_big_pos_int.json",
    "i_number_very_big_negative_int.json",
    "i_object_key_lone_2nd_surrogate.json",
    "i_string_1st_surrogate_but_2nd_missing.json",
    "i_string_1st_valid_surrogate_2nd_invalid.json",
    "i_string_incomplete_surrogate_and_escape_valid.json",
    "i_string_incomplete_surrogate_pair.json",
    "i_string_incomplete_surrogates_escape_valid.json",
    "i_string_invalid_lonely_surrogate.json",
    "i_string_invalid_surrogate.json",
    "i_string_inverted_surrogates_U+1D11E.json",
    "i_string_lone_second_surrogate.json",
];

fn check_cases(prefix: &str, minimum: usize, expect_ok: bool) -> Result<(), String> {
    let mut seen = 0;
    let mut failures: Vec<String> = Vec::new();
    for (name, input) in cases() {
        if !name.starts_with(prefix) {
            continue;
        }
        seen += 1;
        match (parse(input), expect_ok) {
            (Ok(_), true) | (Err(_), false) => {}
            (Ok(value), false) => {
                failures.push(format!("{name} {} was accepted as {value:?}", show(input)))
            }
            (Err(e), true) => failures.push(format!("{name} {} was rejected: {e}", show(input))),
        }
    }
    if seen < minimum {
        return Err(format!(
            "expected at least {minimum} {prefix} cases, found {seen}"
        ));
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "{} of {seen} {prefix} cases failed:\n  {}",
            failures.len(),
            failures.join("\n  ")
        ))
    }
}

pub fn check_suite_accepts_y_cases() -> Result<(), String> {
    check_cases("y_", 95, true)
}

pub fn check_suite_rejects_n_cases() -> Result<(), String> {
    check_cases("n_", 186, false)
}

/// The `i_` cases only have to return without panicking; this also pins which way each one goes.
pub fn check_suite_i_cases_as_documented() -> Result<(), String> {
    let mut seen = 0;
    let mut failures: Vec<String> = Vec::new();
    for (name, input) in cases() {
        if !name.starts_with("i_") {
            continue;
        }
        seen += 1;
        let expect_ok = ACCEPTED_I_CASES.contains(&name);
        let accepted = parse(input).is_ok();
        if accepted != expect_ok {
            failures.push(format!(
                "{name} {}: accepted={accepted}, documented={expect_ok}",
                show(input)
            ));
        }
    }
    if seen < 35 {
        return Err(format!("expected at least 35 i_ cases, found {seen}"));
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join("\n  "))
    }
}

/// Every accepted case survives parse -> to_string -> parse unchanged.
pub fn check_suite_round_trips() -> Result<(), String> {
    let mut checked = 0;
    let mut failures: Vec<String> = Vec::new();
    for (name, input) in cases() {
        let Ok(first) = parse(input) else {
            continue;
        };
        checked += 1;
        let text = to_string(&first);
        match parse(text.as_bytes()) {
            Ok(second) if second == first => {}
            Ok(second) => failures.push(format!(
                "{name}: {first:?} came back as {second:?} via {text:?}"
            )),
            Err(e) => failures.push(format!("{name}: output {text:?} does not parse: {e}")),
        }
    }
    if checked < 95 {
        return Err(format!("only {checked} cases parsed"));
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join("\n  "))
    }
}

/// A few accepted cases whose decoded value is easy to state exactly.
pub fn check_suite_selected_values() -> Result<(), String> {
    let expected: Vec<(&str, Json)> = vec![
        (
            "y_string_surrogates_U+1D11E_MUSICAL_SYMBOL_G_CLEF.json",
            Json::Array(vec![Json::string("\u{1D11E}")]),
        ),
        (
            "i_string_inverted_surrogates_U+1D11E.json",
            Json::Array(vec![Json::string("\u{FFFD}\u{FFFD}")]),
        ),
        (
            "i_string_invalid_surrogate.json",
            Json::Array(vec![Json::string("\u{FFFD}abc")]),
        ),
        (
            "i_number_real_pos_overflow.json",
            Json::Array(vec![Json::Number("123123e100000".to_string())]),
        ),
        ("y_object_duplicated_key.json", parse_text(r#"{"a":"c"}"#)),
    ];
    let all = cases();
    let mut failures: Vec<String> = Vec::new();
    for (name, want) in expected {
        let Some(input) = case_input(&all, name) else {
            failures.push(format!("{name}: not in the suite"));
            continue;
        };
        match parse(input) {
            Ok(got) if got == want => {}
            Ok(got) => failures.push(format!("{name}: expected {want:?}, got {got:?}")),
            Err(e) => failures.push(format!("{name}: rejected: {e}")),
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join("\n  "))
    }
}

fn case_input(all: &[(&'static str, &'static [u8])], name: &str) -> Option<&'static [u8]> {
    for (case_name, input) in all {
        if *case_name == name {
            return Some(input);
        }
    }
    None
}

fn parse_text(text: &str) -> Json {
    parse(text.as_bytes()).unwrap_or(Json::Null)
}
