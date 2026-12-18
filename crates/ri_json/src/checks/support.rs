//! Small helpers shared by the checks. Each returns `Err` with expected and actual values instead of
//! panicking.

use crate::{Json, JsonError, parse};

/// Printable form of possibly-binary input for failure messages, cut to a readable length.
pub fn show(input: &[u8]) -> String {
    let limit = 80;
    let cut: &[u8] = match input.get(..limit) {
        Some(head) => head,
        None => input,
    };
    let mut shown = String::new();
    for b in cut {
        if (0x20..0x7F).contains(b) && *b != b'\\' {
            shown.push(*b as char);
        } else {
            shown.push_str(format!("\\x{b:02X}").as_str());
        }
    }
    if input.len() > limit {
        shown.push_str(format!("... ({} bytes)", input.len()).as_str());
    }
    shown
}

pub fn parse_ok(input: &[u8]) -> Result<Json, String> {
    match parse(input) {
        Ok(value) => Ok(value),
        Err(e) => Err(format!("parse({}) failed: {e}", show(input))),
    }
}

pub fn parse_err(input: &[u8]) -> Result<JsonError, String> {
    match parse(input) {
        Ok(value) => Err(format!(
            "parse({}) should fail but gave {value:?}",
            show(input)
        )),
        Err(e) => Ok(e),
    }
}

pub fn expect_text(what: &str, actual: &str, expected: &str) -> Result<(), String> {
    if actual == expected {
        return Ok(());
    }
    Err(format!("{what}: expected {expected:?}, got {actual:?}"))
}

pub fn expect_json(what: &str, actual: &Json, expected: &Json) -> Result<(), String> {
    if actual == expected {
        return Ok(());
    }
    Err(format!("{what}: expected {expected:?}, got {actual:?}"))
}

/// Parses `input` and expects a single string value equal to `expected`.
pub fn expect_parsed_string(input: &str, expected: &str) -> Result<(), String> {
    let value = parse_ok(input.as_bytes())?;
    match value.as_str() {
        Some(text) => expect_text(input, text, expected),
        None => Err(format!(
            "parse({input:?}) gave {value:?}, expected a string"
        )),
    }
}

/// Expects `parse(input)` to fail with exactly `message` at `offset`.
pub fn expect_error(input: &[u8], message: &str, offset: usize) -> Result<(), String> {
    let e = parse_err(input)?;
    if e.message == message && e.offset == offset {
        return Ok(());
    }
    Err(format!(
        "parse({}): expected \"{message} at byte {offset}\", got \"{e}\"",
        show(input)
    ))
}

/// Gathers the failures of many sub-checks into one result, so one run reports all of them.
pub fn collect(results: Vec<Result<(), String>>) -> Result<(), String> {
    let mut failures: Vec<String> = Vec::new();
    for result in results {
        if let Err(message) = result {
            failures.push(message);
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "{} failure(s):\n  {}",
            failures.len(),
            failures.join("\n  ")
        ))
    }
}
