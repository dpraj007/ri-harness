//! Checks for serialised output, the builder methods and the accessors.
//!
//! The expected strings are what Node's `JSON.stringify(JSON.parse(MIXED))` and
//! `JSON.stringify(JSON.parse(MIXED), null, 2)` print.

use crate::checks::support::{collect, expect_json, expect_text, parse_ok};
use crate::{Json, to_string, to_string_pretty, write_json};

const MIXED: &str = r#"{"name":"ri","version":12,"ratio":-0.5,"big":1e+21,"ok":true,"off":false,"none":null,"tags":["a","b\"c",[],{}],"dup":1,"nested":{"empty":{},"list":[1,[2,[3]]],"text":"tab\there\nnew\r\u0001\u001f\u007f\u2028\u2029\b\f \u00e9\ud83d\ude00 \\ \/"},"dup":2}"#;

const MIXED_COMPACT: &str = r#"{"name":"ri","version":12,"ratio":-0.5,"big":1e+21,"ok":true,"off":false,"none":null,"tags":["a","b\"c",[],{}],"dup":2,"nested":{"empty":{},"list":[1,[2,[3]]],"text":"TEXT"}}"#;

const MIXED_PRETTY: &str = r#"{
  "name": "ri",
  "version": 12,
  "ratio": -0.5,
  "big": 1e+21,
  "ok": true,
  "off": false,
  "none": null,
  "tags": [
    "a",
    "b\"c",
    [],
    {}
  ],
  "dup": 2,
  "nested": {
    "empty": {},
    "list": [
      1,
      [
        2,
        [
          3
        ]
      ]
    ],
    "text": "TEXT"
  }
}"#;

/// The "text" member as `JSON.stringify` writes it: DEL, U+2028, U+2029 and non-ASCII stay raw.
fn mixed_text_out() -> String {
    let mut text = String::from(r#"tab\there\nnew\r\u0001\u001f"#);
    text.push_str("\u{7f}\u{2028}\u{2029}");
    text.push_str(r#"\b\f "#);
    text.push_str("\u{e9}\u{1F600}");
    text.push_str(r#" \\ /"#);
    text
}

pub fn check_compact_output_matches_javascript() -> Result<(), String> {
    let value = parse_ok(MIXED.as_bytes())?;
    let expected = MIXED_COMPACT.replace("TEXT", mixed_text_out().as_str());
    let mut appended = String::from("data: ");
    write_json(&mut appended, &value);
    collect(vec![
        expect_text("to_string", to_string(&value).as_str(), expected.as_str()),
        expect_text(
            "write_json",
            appended.as_str(),
            format!("data: {expected}").as_str(),
        ),
    ])
}

pub fn check_pretty_output_matches_javascript() -> Result<(), String> {
    let value = parse_ok(MIXED.as_bytes())?;
    let expected = MIXED_PRETTY.replace("TEXT", mixed_text_out().as_str());
    let pretty = to_string_pretty(&value);
    let mut results = vec![expect_text(
        "to_string_pretty",
        pretty.as_str(),
        expected.as_str(),
    )];
    // The pretty form parses back to the same value.
    results.push(
        parse_ok(pretty.as_bytes())
            .and_then(|back: Json| expect_json("pretty round trip", &back, &value)),
    );
    collect(results)
}

pub fn check_scalar_and_empty_output() -> Result<(), String> {
    let mut nested_empty = Json::array();
    nested_empty.push(Json::array());
    nested_empty.push(Json::object());
    collect(vec![
        expect_text("null", to_string_pretty(&Json::Null).as_str(), "null"),
        expect_text("true", to_string(&Json::Bool(true)).as_str(), "true"),
        expect_text(
            "string",
            to_string_pretty(&Json::string("a\"b")).as_str(),
            r#""a\"b""#,
        ),
        expect_text(
            "empty array",
            to_string_pretty(&Json::array()).as_str(),
            "[]",
        ),
        expect_text(
            "empty object",
            to_string_pretty(&Json::object()).as_str(),
            "{}",
        ),
        expect_text("nested empty", to_string(&nested_empty).as_str(), "[[],{}]"),
        expect_text(
            "nested empty pretty",
            to_string_pretty(&nested_empty).as_str(),
            "[\n  [],\n  {}\n]",
        ),
    ])
}

/// The writer keeps its own stack, so values built in code may nest deeper than the parser allows.
pub fn check_writes_values_deeper_than_parse_limit() -> Result<(), String> {
    let depth = 2000;
    let mut value = Json::array();
    for _ in 1..depth {
        value = Json::Array(vec![value]);
    }
    let text = to_string(&value);
    let expected = format!("{}{}", "[".repeat(depth), "]".repeat(depth));
    if text != expected {
        return Err(format!(
            "{depth} nested arrays written as {} bytes, expected {}",
            text.len(),
            expected.len()
        ));
    }
    Ok(())
}

fn build_request() -> Json {
    let mut message = Json::object();
    message.set("role", Json::string("user"));
    message.set("content", Json::string("hi \"there\"\n\u{e9}"));
    let mut messages = Json::array();
    messages.push(message);
    let mut request = Json::object();
    request.set("model", Json::string("m1"));
    request.set("max_tokens", Json::int(1024));
    request.set("messages", messages);
    request.set("stream", Json::Bool(true));
    request.set("temperature", Json::number("0.7").unwrap_or(Json::Null));
    request.set("model", Json::string("m2"));
    request
}

pub fn check_builder_round_trip() -> Result<(), String> {
    let request = build_request();
    let text = to_string(&request);
    let expected = "{\"model\":\"m2\",\"max_tokens\":1024,\"messages\":[{\"role\":\"user\",\
                    \"content\":\"hi \\\"there\\\"\\n\u{e9}\"}],\"stream\":true,\"temperature\":0.7}";
    let mut not_object = Json::array();
    let mut not_array = Json::object();
    collect(vec![
        expect_text("request", text.as_str(), expected),
        parse_ok(text.as_bytes())
            .and_then(|back: Json| expect_json("request round trip", &back, &request)),
        if not_object.set("k", Json::Null) {
            Err("set on an array returned true".to_string())
        } else {
            Ok(())
        },
        if not_array.push(Json::Null) {
            Err("push on an object returned true".to_string())
        } else {
            Ok(())
        },
        expect_text("unchanged", to_string(&not_object).as_str(), "[]"),
        expect_text("unchanged", to_string(&not_array).as_str(), "{}"),
    ])
}

fn expect_some(what: &str, ok: bool) -> Result<(), String> {
    if ok {
        Ok(())
    } else {
        Err(format!("accessor failed: {what}"))
    }
}

pub fn check_accessors() -> Result<(), String> {
    let value = parse_ok(br#"{"s":"x","b":false,"n":3,"a":[null,1],"o":{"k":"v"},"z":null}"#)?;
    let names: Vec<&str> = ["s", "b", "n", "a", "o", "z"]
        .iter()
        .map(|key: &&str| {
            value
                .get(key)
                .map(|v: &Json| v.type_name())
                .unwrap_or("missing")
        })
        .collect();
    collect(vec![
        expect_text(
            "type names",
            names.join(",").as_str(),
            "string,boolean,number,array,object,null",
        ),
        expect_some(
            "get s as_str",
            matches!(value.get("s").and_then(|v: &Json| v.as_str()), Some("x")),
        ),
        expect_some(
            "get b as_bool",
            matches!(value.get("b").and_then(|v: &Json| v.as_bool()), Some(false)),
        ),
        expect_some(
            "get n as_u64",
            matches!(value.get("n").and_then(|v: &Json| v.as_u64()), Some(3)),
        ),
        expect_some(
            "at 0 is_null",
            matches!(
                value.get("a").and_then(|v: &Json| v.at(0)),
                Some(Json::Null)
            ),
        ),
        expect_some(
            "at 2 missing",
            value.get("a").and_then(|v: &Json| v.at(2)).is_none(),
        ),
        expect_some(
            "as_array len",
            matches!(value.get("a").and_then(|v: &Json| v.as_array()), Some(items) if items.len() == 2),
        ),
        expect_some(
            "nested get",
            matches!(
                value
                    .get("o")
                    .and_then(|v: &Json| v.get("k"))
                    .and_then(|v: &Json| v.as_str()),
                Some("v")
            ),
        ),
        expect_some(
            "as_object len",
            matches!(value.as_object(), Some(members) if members.len() == 6),
        ),
        expect_some("missing key", value.get("nope").is_none()),
        expect_some("get on array", Json::array().get("s").is_none()),
        expect_some("at on object", value.at(0).is_none()),
        expect_some("as_str on number", Json::int(1).as_str().is_none()),
        expect_some("as_i64 on string", Json::string("1").as_i64().is_none()),
        expect_some("is_null on false", !Json::Bool(false).is_null()),
    ])
}
