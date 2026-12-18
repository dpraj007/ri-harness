//! Tool-call preparation: Pi's coercions, the edit tool's argument repair, and Pi's error texts.

use ri_json::Json;

use crate::checks::support::{expect_eq, expect_text};
use crate::js::json::js_parse;
use crate::tool_specs::builtin_tools;
use crate::validation::prepare_tool_call;

pub const NAMES: &[&str] = &[
    "validation_valid_arguments_unchanged",
    "validation_number_coercions",
    "validation_string_coercions",
    "validation_optional_null_dropped",
    "validation_single_value_wrapped",
    "validation_edit_arguments_repaired",
    "validation_error_texts",
    "validation_nested_error_paths",
];

pub fn run(name: &str) -> Option<Result<(), String>> {
    let result = match name {
        "validation_valid_arguments_unchanged" => check_valid_arguments_unchanged(),
        "validation_number_coercions" => check_number_coercions(),
        "validation_string_coercions" => check_string_coercions(),
        "validation_optional_null_dropped" => check_optional_null_dropped(),
        "validation_single_value_wrapped" => check_single_value_wrapped(),
        "validation_edit_arguments_repaired" => check_edit_arguments_repaired(),
        "validation_error_texts" => check_error_texts(),
        "validation_nested_error_paths" => check_nested_error_paths(),
        _ => return None,
    };
    Some(result)
}

/// Prepares a call; returns the arguments to run with (or the error) and the transcript's copy.
fn prepare(
    tool: &str,
    arguments: &str,
    error: Option<&str>,
) -> Result<(Result<String, String>, String), String> {
    // Arguments arrive parsed as JavaScript parses them (numbers normalised).
    let mut value: Json = js_parse(arguments)?;
    let result = prepare_tool_call(builtin_tools().as_slice(), tool, &mut value, error);
    Ok((
        result.map(|v: Json| ri_json::to_string(&v)),
        ri_json::to_string(&value),
    ))
}

fn expect_coerced(tool: &str, arguments: &str, expected: &str) -> Result<(), String> {
    let (result, _) = prepare(tool, arguments, None)?;
    match result {
        Ok(coerced) => expect_text(arguments, expected, coerced.as_str()),
        Err(message) => Err(format!("{arguments}: unexpected error {message}")),
    }
}

fn expect_error(tool: &str, arguments: &str, expected: &str) -> Result<(), String> {
    let (result, _) = prepare(tool, arguments, None)?;
    match result {
        Ok(coerced) => Err(format!("{arguments}: accepted as {coerced}")),
        Err(message) => expect_text(arguments, expected, message.as_str()),
    }
}

fn check_valid_arguments_unchanged() -> Result<(), String> {
    let cases = [
        ("read", r#"{"path":"a.txt","offset":10,"limit":5}"#),
        ("bash", r#"{"command":"ls -la","timeout":30}"#),
        (
            "edit",
            r#"{"path":"f","edits":[{"oldText":"a","newText":"b"},{"oldText":"c","newText":""}]}"#,
        ),
        ("write", r#"{"path":"f","content":""}"#),
        ("read", r#"{"path":"a","extra":true}"#),
    ];
    for (tool, arguments) in cases {
        expect_coerced(tool, arguments, arguments)?;
    }
    Ok(())
}

fn check_number_coercions() -> Result<(), String> {
    expect_coerced(
        "read",
        r#"{"path":"a","offset":"42"}"#,
        r#"{"path":"a","offset":42}"#,
    )?;
    expect_coerced(
        "read",
        r#"{"path":"a","offset":" 7 "}"#,
        r#"{"path":"a","offset":7}"#,
    )?;
    expect_coerced(
        "read",
        r#"{"path":"a","limit":"1.50"}"#,
        r#"{"path":"a","limit":1.5}"#,
    )?;
    expect_coerced(
        "bash",
        r#"{"command":"x","timeout":"0x10"}"#,
        r#"{"command":"x","timeout":16}"#,
    )?;
    expect_coerced(
        "bash",
        r#"{"command":"x","timeout":true}"#,
        r#"{"command":"x","timeout":1}"#,
    )?;
    expect_coerced(
        "bash",
        r#"{"command":"x","timeout":"false"}"#,
        r#"{"command":"x","timeout":0}"#,
    )?;
    expect_coerced(
        "bash",
        r#"{"command":"x","timeout":1e3}"#,
        r#"{"command":"x","timeout":1000}"#,
    )
}

fn check_string_coercions() -> Result<(), String> {
    expect_coerced("read", r#"{"path":42}"#, r#"{"path":"42"}"#)?;
    expect_coerced(
        "write",
        r#"{"path":"f","content":true}"#,
        r#"{"path":"f","content":"true"}"#,
    )?;
    expect_coerced(
        "write",
        r#"{"path":"f","content":1.0}"#,
        r#"{"path":"f","content":"1"}"#,
    )?;
    // A required string that is null becomes the text "null", as TypeBox's conversion does.
    expect_coerced("read", r#"{"path":null}"#, r#"{"path":"null"}"#)
}

fn check_optional_null_dropped() -> Result<(), String> {
    expect_coerced(
        "read",
        r#"{"path":"a","offset":null,"limit":null}"#,
        r#"{"path":"a"}"#,
    )?;
    expect_coerced(
        "bash",
        r#"{"command":"ls","timeout":null}"#,
        r#"{"command":"ls"}"#,
    )
}

fn check_single_value_wrapped() -> Result<(), String> {
    // The schema-level wrap of a single value into an array (no edit repair involved: an object
    // without oldText/newText strings is not repaired by the edit tool).
    expect_error(
        "edit",
        r#"{"path":"f","edits":{"oldText":"a"}}"#,
        "Validation failed for tool \"edit\":\n  - edits.0.newText: missing\n\nReceived arguments:\n{\n  \"path\": \"f\",\n  \"edits\": {\n    \"oldText\": \"a\"\n  }\n}",
    )
}

fn check_edit_arguments_repaired() -> Result<(), String> {
    let expected = r#"{"path":"f","edits":[{"oldText":"a","newText":"b"}]}"#;
    // A single edit object becomes a one-element array, in the transcript too.
    let (result, transcript) = prepare(
        "edit",
        r#"{"path":"f","edits":{"oldText":"a","newText":"b"}}"#,
        None,
    )?;
    expect_eq("single object", &Ok(expected.to_string()), &result)?;
    expect_text("single object in transcript", expected, transcript.as_str())?;
    // Edits sent as JSON text are parsed.
    let (result, transcript) = prepare(
        "edit",
        r#"{"path":"f","edits":"[{\"oldText\":\"a\",\"newText\":\"b\"}]"}"#,
        None,
    )?;
    expect_eq("JSON text", &Ok(expected.to_string()), &result)?;
    expect_text("JSON text in transcript", expected, transcript.as_str())?;
    // The legacy top-level pair is moved into edits; the transcript keeps what the model sent.
    let legacy = r#"{"path":"f","oldText":"a","newText":"b"}"#;
    let (result, transcript) = prepare("edit", legacy, None)?;
    expect_eq("legacy", &Ok(expected.to_string()), &result)?;
    expect_text("legacy transcript", legacy, transcript.as_str())?;
    // Legacy pair appended after existing edits.
    expect_coerced(
        "edit",
        r#"{"path":"f","edits":[{"oldText":"x","newText":"y"}],"oldText":"a","newText":"b"}"#,
        r#"{"path":"f","edits":[{"oldText":"x","newText":"y"},{"oldText":"a","newText":"b"}]}"#,
    )
}

fn check_error_texts() -> Result<(), String> {
    let (unknown, _) = prepare("nope", "{}", None)?;
    expect_eq(
        "unknown tool",
        &Err(String::from("Tool nope not found")),
        &unknown,
    )?;
    let (invalid, _) = prepare(
        "read",
        "{}",
        Some("Unexpected end of JSON input\n\nReceived arguments:\n{\"pa"),
    )?;
    expect_eq(
        "arguments error",
        &Err(String::from(
            "Invalid arguments for tool \"read\": Unexpected end of JSON input\n\nReceived arguments:\n{\"pa",
        )),
        &invalid,
    )?;
    expect_error(
        "read",
        "{}",
        "Validation failed for tool \"read\":\n  - path: missing\n\nReceived arguments:\n{}",
    )?;
    expect_error(
        "bash",
        r#"{"command":"ls","timeout":"soon"}"#,
        "Validation failed for tool \"bash\":\n  - timeout: expected number, got string\n\nReceived arguments:\n{\n  \"command\": \"ls\",\n  \"timeout\": \"soon\"\n}",
    )?;
    expect_error(
        "read",
        r#"{"offset":"x","limit":[1]}"#,
        "Validation failed for tool \"read\":\n  - path: missing\n  - offset: expected number, got string\n  - limit: expected number, got array\n\nReceived arguments:\n{\n  \"offset\": \"x\",\n  \"limit\": [\n    1\n  ]\n}",
    )?;
    expect_error(
        "write",
        r#"{"path":{},"content":"x"}"#,
        "Validation failed for tool \"write\":\n  - path: expected string, got object\n\nReceived arguments:\n{\n  \"path\": {},\n  \"content\": \"x\"\n}",
    )
}

fn check_nested_error_paths() -> Result<(), String> {
    expect_error(
        "edit",
        r#"{"path":"f","edits":[{"oldText":["a"],"newText":"b"},{"oldText":"c"}]}"#,
        "Validation failed for tool \"edit\":\n  - edits.0.oldText: expected string, got array\n  - edits.1.newText: missing\n\nReceived arguments:\n{\n  \"path\": \"f\",\n  \"edits\": [\n    {\n      \"oldText\": [\n        \"a\"\n      ],\n      \"newText\": \"b\"\n    },\n    {\n      \"oldText\": \"c\"\n    }\n  ]\n}",
    )?;
    expect_error(
        "edit",
        r#"{"path":"f","edits":[3]}"#,
        "Validation failed for tool \"edit\":\n  - edits.0: expected object, got integer\n\nReceived arguments:\n{\n  \"path\": \"f\",\n  \"edits\": [\n    3\n  ]\n}",
    )
}
