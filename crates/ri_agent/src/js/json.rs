//! `JSON.parse` as Pi uses it: strict parsing with V8's error messages, Pi's `parseJsonWithRepair`
//! fallback (`packages/ai/src/utils/json-parse.ts`), and the number rewriting a parse/stringify round
//! trip through JavaScript performs.

use ri_json::Json;

use crate::js::number::normalize_json_number;
use crate::js::v8_error::v8_parse_error;

/// Deepest value `normalize_numbers` rewrites. Parsed values are at most `ri_json::MAX_DEPTH` deep;
/// anything deeper is left as it is rather than risking the stack.
const MAX_NORMALIZE_DEPTH: usize = 512;

/// `JSON.parse(text)`: the value with JavaScript's number forms, or V8's error message.
pub fn js_parse(text: &str) -> Result<Json, String> {
    match ri_json::parse_str(text) {
        Ok(value) => Ok(normalize_numbers(value)),
        // V8 may accept what ri_json refuses (nesting deeper than its limit); then ri_json's reason is
        // the best description there is.
        Err(error) => Err(v8_parse_error(text).unwrap_or_else(|| error.to_string())),
    }
}

/// Pi's `parseJsonWithRepair`: parse; on failure repair the string literals and, if that changed
/// anything, parse again (reporting the second parse's error).
pub fn js_parse_with_repair(text: &str) -> Result<Json, String> {
    match js_parse(text) {
        Ok(value) => Ok(value),
        Err(first) => {
            let repaired = repair_json(text);
            if repaired != text {
                js_parse(repaired.as_str())
            } else {
                Err(first)
            }
        }
    }
}

/// Pi's `repairJson`: inside string literals, escapes raw control characters and doubles a backslash
/// that does not start a valid escape.
pub fn repair_json(json: &str) -> String {
    let chars: Vec<char> = json.chars().collect();
    let mut repaired = String::with_capacity(json.len() + 8);
    let mut in_string = false;
    let mut index = 0usize;
    while let Some(c) = chars.get(index).copied() {
        index += 1;
        if !in_string {
            repaired.push(c);
            if c == '"' {
                in_string = true;
            }
            continue;
        }
        if c == '"' {
            repaired.push(c);
            in_string = false;
            continue;
        }
        if c == '\\' {
            match chars.get(index).copied() {
                None => repaired.push_str("\\\\"),
                Some('u') if four_hex(&chars, index + 1) => {
                    repaired.push_str("\\u");
                    for k in 0..4 {
                        if let Some(h) = chars.get(index + 1 + k) {
                            repaired.push(*h);
                        }
                    }
                    index += 5;
                }
                Some(next) if matches!(next, '"' | '\\' | '/' | 'b' | 'f' | 'n' | 'r' | 't') => {
                    repaired.push('\\');
                    repaired.push(next);
                    index += 1;
                }
                Some(_) => repaired.push_str("\\\\"),
            }
            continue;
        }
        if (c as u32) <= 0x1F {
            push_control_escape(&mut repaired, c);
        } else {
            repaired.push(c);
        }
    }
    repaired
}

fn four_hex(chars: &[char], from: usize) -> bool {
    (0..4).all(|k: usize| {
        chars
            .get(from + k)
            .map(|c: &char| c.is_ascii_hexdigit())
            .unwrap_or(false)
    })
}

fn push_control_escape(out: &mut String, c: char) {
    match c {
        '\u{08}' => out.push_str("\\b"),
        '\u{0C}' => out.push_str("\\f"),
        '\n' => out.push_str("\\n"),
        '\r' => out.push_str("\\r"),
        '\t' => out.push_str("\\t"),
        _ => out.push_str(format!("\\u{:04x}", c as u32).as_str()),
    }
}

/// Rewrites every number as JavaScript would print it after `JSON.parse` (`1.0` → `1`, `1e400` → `null`).
pub fn normalize_numbers(value: Json) -> Json {
    normalize_at(value, 0)
}

fn normalize_at(value: Json, depth: usize) -> Json {
    if depth > MAX_NORMALIZE_DEPTH {
        return value;
    }
    match value {
        Json::Number(text) => match normalize_json_number(text.as_str()) {
            Some(normal) => Json::Number(normal),
            None => Json::Null,
        },
        Json::Array(items) => Json::Array(
            items
                .into_iter()
                .map(|item: Json| normalize_at(item, depth + 1))
                .collect(),
        ),
        Json::Object(members) => Json::Object(
            members
                .into_iter()
                .map(|(key, item): (String, Json)| (key, normalize_at(item, depth + 1)))
                .collect(),
        ),
        other => other,
    }
}

/// JavaScript's `String(value)` for a parsed JSON value, as template literals render it in messages.
pub fn js_string(value: &Json) -> String {
    match value {
        Json::Null => String::from("null"),
        Json::Bool(flag) => String::from(if *flag { "true" } else { "false" }),
        Json::Number(text) => text.clone(),
        Json::String(text) => text.clone(),
        Json::Array(items) => {
            let parts: Vec<String> = items
                .iter()
                .map(|item: &Json| match item {
                    Json::Null => String::new(),
                    Json::Array(_) => String::new(),
                    other => js_string(other),
                })
                .collect();
            parts.join(",")
        }
        Json::Object(_) => String::from("[object Object]"),
    }
}

/// JavaScript truthiness of a parsed JSON value.
pub fn is_truthy(value: &Json) -> bool {
    match value {
        Json::Null => false,
        Json::Bool(flag) => *flag,
        Json::Number(text) => !matches!(text.as_str(), "0" | "-0"),
        Json::String(text) => !text.is_empty(),
        Json::Array(_) | Json::Object(_) => true,
    }
}
