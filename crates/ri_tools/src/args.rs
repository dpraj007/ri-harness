//! Reading tool arguments that the agent loop has normally validated already. Anything that slipped
//! past validation (a wrong type, a missing field) becomes an error result in the form of Pi's
//! validation error (`packages/ai/src/utils/validation.ts`, MIT, Copyright (c) 2026 Earendil Inc.),
//! never a panic. `null` counts as an omitted optional field, as Pi's validator coerces it.

use ri_json::Json;

/// A number argument: its JSON text and its nearest double (`None` when it overflows).
#[derive(Debug, Clone, PartialEq)]
pub struct NumberArg {
    pub text: String,
    pub value: Option<f64>,
}

impl NumberArg {
    /// The value truncated toward zero and saturated to `i64`; an overflowing value counts as
    /// infinite (`f64 as i64` saturates).
    pub fn truncated(&self) -> i64 {
        match self.value {
            Some(value) => value.trunc() as i64,
            None if self.text.starts_with('-') => i64::MIN,
            None => i64::MAX,
        }
    }

    /// Whether the number is an integer that fits in `i64`, so `truncated` is exact.
    pub fn is_exact_integer(&self) -> bool {
        match self.value {
            Some(value) => value.trunc() == value && value.abs() < 9.0e18,
            None => false,
        }
    }
}

/// `Validation failed for tool "<tool>":\n  - <field>: <problem>\n\nReceived arguments:\n<JSON>`.
pub fn validation_error(tool: &str, field: &str, problem: &str, arguments: &Json) -> String {
    format!(
        "Validation failed for tool \"{tool}\":\n  - {field}: {problem}\n\nReceived arguments:\n{}",
        ri_json::to_string_pretty(arguments)
    )
}

fn expected(kind: &str, got: &Json) -> String {
    format!("expected {kind}, got {}", got.type_name())
}

/// The arguments must be an object.
pub fn check_object(tool: &str, arguments: &Json) -> Result<(), String> {
    match arguments {
        Json::Object(_) => Ok(()),
        other => Err(validation_error(tool, "root", expected("object", other).as_str(), arguments)),
    }
}

/// A required string field.
pub fn required_string<'a>(tool: &str, arguments: &'a Json, field: &str) -> Result<&'a str, String> {
    match arguments.get(field) {
        Some(Json::String(text)) => Ok(text.as_str()),
        None | Some(Json::Null) => Err(validation_error(tool, field, "missing", arguments)),
        Some(other) => Err(validation_error(tool, field, expected("string", other).as_str(), arguments)),
    }
}

/// An optional number field.
pub fn optional_number(tool: &str, arguments: &Json, field: &str) -> Result<Option<NumberArg>, String> {
    let value = match arguments.get(field) {
        None | Some(Json::Null) => return Ok(None),
        Some(value) => value,
    };
    match value {
        Json::Number(text) => Ok(Some(NumberArg { text: text.clone(), value: value.as_f64() })),
        other => Err(validation_error(tool, field, expected("number", other).as_str(), arguments)),
    }
}

/// An optional string field, for the edit tool's legacy `oldText`/`newText` (anything else is ignored,
/// as Pi ignores them unless both are strings).
pub fn optional_string<'a>(arguments: &'a Json, field: &str) -> Option<&'a str> {
    arguments.get(field).and_then(|value: &Json| value.as_str())
}
