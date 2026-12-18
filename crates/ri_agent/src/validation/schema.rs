//! JSON Schema coercion and checking for tool arguments, ported from Pi's schema package
//! (`packages/schema/src/coerce.ts` and `explain.ts`), for the keywords tool schemas use: `type` (one
//! name or a list), `properties`, `required`, `additionalProperties`, and `items` (one schema or a
//! tuple list). Other keywords (`enum`, `const`, `anyOf`, `$ref`, string and number bounds, ...) are
//! ignored, so a schema that relies on them is checked less strictly than Pi would check it.
//!
//! Coercion runs Pi's three passes in order: drop `null` from optional properties that do not accept
//! it; TypeBox's conversions (`"42"` → 42 for a number, a single value → a one-item array, `true` →
//! `"true"` for a string, ...); then Ajv-style primitive coercion by `type`. The walks recurse once per
//! level of the arguments, which `ri_json` limits to 256.

use ri_json::Json;

use crate::js::json::js_string;
use crate::js::number::{format_js_number, js_to_number, trim_js_whitespace};

/// One validation failure: the path segments from the root and Pi's message.
pub struct SchemaError {
    pub path: Vec<String>,
    pub message: String,
}

impl SchemaError {
    /// The path as Pi shows it: segments joined with dots, `root` for the value itself.
    pub fn display_path(&self) -> String {
        if self.path.is_empty() {
            String::from("root")
        } else {
            self.path.join(".")
        }
    }
}

/// Pi's `coerce()`: the three coercion passes.
pub fn coerce(value: Json, schema: &Json) -> Json {
    let without_nulls = drop_optional_nulls(value, schema);
    let converted = convert(schema, without_nulls);
    coerce_types(converted, schema)
}

/// Pi's `errors()`: every failure, or none when the value is valid.
pub fn schema_errors(value: &Json, schema: &Json) -> Vec<SchemaError> {
    let mut out: Vec<SchemaError> = Vec::new();
    let mut path: Vec<String> = Vec::new();
    walk(schema, value, &mut path, &mut out);
    out
}

fn number_value(value: &Json) -> Option<f64> {
    match value {
        Json::Number(_) => value.as_f64(),
        _ => None,
    }
}

fn js_number(value: f64) -> Json {
    if value.is_finite() {
        Json::Number(format_js_number(value))
    } else {
        Json::Null
    }
}

fn schema_types(schema: &Json) -> Vec<&str> {
    match schema.get("type") {
        Some(Json::String(name)) => vec![name.as_str()],
        Some(Json::Array(names)) => names.iter().filter_map(|n: &Json| n.as_str()).collect(),
        _ => Vec::new(),
    }
}

fn matches_type(value: &Json, kind: &str) -> bool {
    match kind {
        "string" => matches!(value, Json::String(_)),
        "number" => number_value(value)
            .map(|n: f64| n.is_finite())
            .unwrap_or(false),
        "integer" => number_value(value)
            .map(|n: f64| n.is_finite() && n.trunc() == n)
            .unwrap_or(false),
        "boolean" => matches!(value, Json::Bool(_)),
        "null" => matches!(value, Json::Null),
        "array" => matches!(value, Json::Array(_)),
        "object" => matches!(value, Json::Object(_)),
        _ => false,
    }
}

fn type_name(value: &Json) -> &'static str {
    match value {
        Json::Number(_) => {
            if matches_type(value, "integer") {
                "integer"
            } else {
                "number"
            }
        }
        other => other.type_name(),
    }
}

/// The schema of an array item: a tuple's entry, or `items`.
fn item_schema(schema: &Json, index: usize) -> Option<&Json> {
    match schema.get("items") {
        Some(Json::Array(tuple)) => tuple.get(index),
        other => other,
    }
}

fn is_required(schema: &Json, key: &str) -> bool {
    match schema.get("required") {
        Some(Json::Array(names)) => names.iter().any(|n: &Json| n.as_str() == Some(key)),
        _ => false,
    }
}

fn property<'a>(schema: &'a Json, key: &str) -> Option<&'a Json> {
    schema.get("properties").and_then(|p: &Json| p.get(key))
}

fn object_schema(schema: Option<&Json>) -> Option<&Json> {
    schema.filter(|s: &&Json| matches!(s, Json::Object(_)))
}

// ------------------------------------------------------------------------------------------------
// Pass 1: optional nulls
// ------------------------------------------------------------------------------------------------

fn drop_optional_nulls(value: Json, schema: &Json) -> Json {
    if !matches!(schema, Json::Object(_)) {
        return value;
    }
    match value {
        Json::Array(items) => Json::Array(
            items
                .into_iter()
                .enumerate()
                .map(|(i, item): (usize, Json)| match item_schema(schema, i) {
                    Some(s) => drop_optional_nulls(item, s),
                    None => item,
                })
                .collect(),
        ),
        Json::Object(members) => {
            let has_properties = object_schema(schema.get("properties")).is_some();
            let additional = object_schema(schema.get("additionalProperties"));
            if !has_properties && additional.is_none() {
                return Json::Object(members);
            }
            let mut out: Vec<(String, Json)> = Vec::with_capacity(members.len());
            for (key, item) in members {
                match property(schema, key.as_str()) {
                    Some(prop) => {
                        let is_ref = prop
                            .get("$ref")
                            .map(|r: &Json| r.as_str().is_some())
                            .unwrap_or(false);
                        let droppable = matches!(item, Json::Null)
                            && !is_required(schema, key.as_str())
                            && !is_ref
                            && !schema_errors(&Json::Null, prop).is_empty();
                        if !droppable {
                            out.push((key, drop_optional_nulls(item, prop)));
                        }
                    }
                    None => match additional {
                        Some(extra) => out.push((key, drop_optional_nulls(item, extra))),
                        None => out.push((key, item)),
                    },
                }
            }
            Json::Object(out)
        }
        other => other,
    }
}

// ------------------------------------------------------------------------------------------------
// Pass 2: TypeBox's conversions
// ------------------------------------------------------------------------------------------------

fn convert(schema: &Json, value: Json) -> Json {
    if !matches!(schema, Json::Object(_)) {
        return value;
    }
    let kind = match schema.get("type") {
        Some(Json::String(kind)) => kind.as_str(),
        Some(_) => return value,
        None if schema.get("properties").is_some() => "object",
        None if schema.get("items").is_some() => "array",
        None => return value,
    };
    match kind {
        "string" => match try_string(&value) {
            Some(text) => Json::String(text),
            None => value,
        },
        "number" => match (&value, try_number(&value)) {
            (Json::Number(_), _) => value,
            (_, Some(n)) => js_number(n),
            _ => value,
        },
        "integer" => match try_number(&value) {
            Some(n) => js_number(n.trunc()),
            None => value,
        },
        "boolean" => match try_boolean(&value) {
            Some(flag) => Json::Bool(flag),
            None => value,
        },
        "null" => {
            if try_null(&value) {
                Json::Null
            } else {
                value
            }
        }
        "array" => convert_array(schema, value),
        "object" => convert_object(schema, value),
        _ => value,
    }
}

fn convert_array(schema: &Json, value: Json) -> Json {
    let tuple = matches!(schema.get("items"), Some(Json::Array(_)));
    match value {
        Json::Array(items) => Json::Array(
            items
                .into_iter()
                .enumerate()
                .map(|(i, item): (usize, Json)| match item_schema(schema, i) {
                    Some(s) => convert(s, item),
                    None => item,
                })
                .collect(),
        ),
        other if tuple => other,
        other => match schema.get("items") {
            Some(items) => Json::Array(vec![convert(items, other)]),
            None => Json::Array(vec![other]),
        },
    }
}

fn convert_object(schema: &Json, value: Json) -> Json {
    match value {
        Json::Object(members) => Json::Object(
            members
                .into_iter()
                .map(|(key, item): (String, Json)| {
                    let next = match property(schema, key.as_str()) {
                        Some(prop) => convert(prop, item),
                        None => match object_schema(schema.get("additionalProperties")) {
                            Some(extra) => convert(extra, item),
                            None => item,
                        },
                    };
                    (key, next)
                })
                .collect(),
        ),
        other => other,
    }
}

fn try_string(value: &Json) -> Option<String> {
    match value {
        Json::Bool(_) | Json::Number(_) | Json::String(_) => Some(js_string(value)),
        Json::Null => Some(String::from("null")),
        _ => None,
    }
}

const MAX_SAFE_INTEGER: f64 = 9007199254740991.0;

fn try_number(value: &Json) -> Option<f64> {
    match value {
        Json::Bool(flag) => Some(if *flag { 1.0 } else { 0.0 }),
        Json::Number(_) => number_value(value),
        Json::Null => Some(0.0),
        Json::String(text) => {
            if let Some(n) = js_to_number(text.as_str()).filter(|n: &f64| n.is_finite()) {
                return Some(n);
            }
            match text.to_lowercase().as_str() {
                "false" => return Some(0.0),
                "true" => return Some(1.0),
                _ => {}
            }
            bigint_suffix(text.as_str())
        }
        _ => None,
    }
}

/// TypeBox reads `12n` as a bigint; it becomes a number when it is a safe integer.
fn bigint_suffix(text: &str) -> Option<f64> {
    let digits = text.strip_suffix('n')?;
    let unsigned = digits.strip_prefix('-').unwrap_or(digits);
    let canonical = unsigned == "0" || (!unsigned.starts_with('0') && !unsigned.is_empty());
    if !canonical || !unsigned.bytes().all(|b: u8| b.is_ascii_digit()) {
        return None;
    }
    let value: f64 = digits.parse::<f64>().ok()?;
    if value.abs() <= MAX_SAFE_INTEGER {
        Some(value)
    } else {
        None
    }
}

fn try_boolean(value: &Json) -> Option<bool> {
    match value {
        Json::Bool(flag) => Some(*flag),
        Json::Number(_) => {
            let n = number_value(value);
            if n == Some(0.0) {
                Some(false)
            } else if n == Some(1.0) {
                Some(true)
            } else {
                None
            }
        }
        Json::Null => Some(false),
        Json::String(text) => {
            let lower = text.to_lowercase();
            if lower == "false" || text == "0" {
                Some(false)
            } else if lower == "true" || text == "1" {
                Some(true)
            } else {
                None
            }
        }
        _ => None,
    }
}

fn try_null(value: &Json) -> bool {
    match value {
        Json::Bool(flag) => !*flag,
        Json::Number(_) => number_value(value) == Some(0.0),
        Json::Null => true,
        Json::String(text) => {
            let lower = text.to_lowercase();
            lower == "undefined" || lower == "null" || text.is_empty() || text == "0"
        }
        _ => false,
    }
}

// ------------------------------------------------------------------------------------------------
// Pass 3: primitive coercion by type
// ------------------------------------------------------------------------------------------------

fn coerce_types(value: Json, schema: &Json) -> Json {
    if !matches!(schema, Json::Object(_)) {
        return value;
    }
    let types = schema_types(schema);
    let mut next = value;
    let union_member = types.len() > 1 && types.iter().any(|t: &&str| matches_type(&next, t));
    if !types.is_empty() && !union_member {
        for kind in &types {
            let candidate = coerce_primitive(&next, kind);
            if let Some(changed) = candidate {
                next = changed;
                break;
            }
        }
    }
    if types.contains(&"object")
        && let Json::Object(members) = next
    {
        let extra = object_schema(schema.get("additionalProperties"));
        next = Json::Object(
            members
                .into_iter()
                .map(|(key, item): (String, Json)| {
                    let coerced = match (property(schema, key.as_str()), extra) {
                        (Some(prop), _) => coerce_types(item, prop),
                        (None, Some(extra_schema)) => coerce_types(item, extra_schema),
                        (None, None) => item,
                    };
                    (key, coerced)
                })
                .collect(),
        );
    }
    if types.contains(&"array")
        && let Json::Array(items) = next
    {
        next = Json::Array(
            items
                .into_iter()
                .enumerate()
                .map(
                    |(i, item): (usize, Json)| match object_schema(item_schema(schema, i)) {
                        Some(s) => coerce_types(item, s),
                        None => item,
                    },
                )
                .collect(),
        );
    }
    next
}

/// Ajv's coercion of a primitive to `kind`; `None` when nothing changes.
fn coerce_primitive(value: &Json, kind: &str) -> Option<Json> {
    match kind {
        "number" | "integer" => match value {
            Json::Null => Some(Json::Number(String::from("0"))),
            Json::String(text) if !trim_js_whitespace(text.as_str()).is_empty() => {
                let n = js_to_number(text.as_str())?;
                let fits = if kind == "number" {
                    n.is_finite()
                } else {
                    n.is_finite() && n.trunc() == n
                };
                if fits { Some(js_number(n)) } else { None }
            }
            Json::Bool(flag) => Some(Json::Number(String::from(if *flag { "1" } else { "0" }))),
            _ => None,
        },
        "boolean" => match value {
            Json::Null => Some(Json::Bool(false)),
            Json::String(text) if text == "true" => Some(Json::Bool(true)),
            Json::String(text) if text == "false" => Some(Json::Bool(false)),
            Json::Number(_) if number_value(value) == Some(1.0) => Some(Json::Bool(true)),
            Json::Number(_) if number_value(value) == Some(0.0) => Some(Json::Bool(false)),
            _ => None,
        },
        "string" => match value {
            Json::Null => Some(Json::String(String::new())),
            Json::Number(_) | Json::Bool(_) => Some(Json::String(js_string(value))),
            _ => None,
        },
        "null" => match value {
            Json::String(text) if text.is_empty() => Some(Json::Null),
            Json::Bool(false) => Some(Json::Null),
            Json::Number(_) if number_value(value) == Some(0.0) => Some(Json::Null),
            _ => None,
        },
        _ => None,
    }
}

// ------------------------------------------------------------------------------------------------
// Checking, with Pi's explanations
// ------------------------------------------------------------------------------------------------

fn walk(schema: &Json, value: &Json, path: &mut Vec<String>, out: &mut Vec<SchemaError>) {
    match schema {
        Json::Bool(true) => return,
        Json::Bool(false) => {
            push(out, path, "no value is allowed here");
            return;
        }
        Json::Object(_) => {}
        _ => return,
    }
    let types = schema_types(schema);
    if schema.get("type").is_some() && !types.iter().any(|t: &&str| matches_type(value, t)) {
        let message = format!("expected {}, got {}", types.join(" or "), type_name(value));
        push(out, path, message.as_str());
        return;
    }
    match value {
        Json::Object(members) => walk_object(schema, members.as_slice(), value, path, out),
        Json::Array(items) => {
            for (index, item) in items.iter().enumerate() {
                if let Some(item_schema) = item_schema(schema, index) {
                    path.push(index.to_string());
                    walk(item_schema, item, path, out);
                    path.pop();
                }
            }
        }
        _ => {}
    }
}

fn walk_object(
    schema: &Json,
    members: &[(String, Json)],
    value: &Json,
    path: &mut Vec<String>,
    out: &mut Vec<SchemaError>,
) {
    if let Some(Json::Array(required)) = schema.get("required") {
        for name in required.iter().filter_map(|n: &Json| n.as_str()) {
            if value.get(name).is_none() {
                path.push(name.to_string());
                push(out, path, "missing");
                path.pop();
            }
        }
    }
    if let Some(Json::Object(properties)) = schema.get("properties") {
        for (name, prop) in properties {
            if let Some(item) = value.get(name.as_str()) {
                path.push(name.clone());
                walk(prop, item, path, out);
                path.pop();
            }
        }
    }
    let additional = schema.get("additionalProperties");
    for (key, item) in members {
        if property(schema, key.as_str()).is_some() {
            continue;
        }
        match additional {
            Some(Json::Bool(false)) => {
                path.push(key.clone());
                push(out, path, "unknown field");
                path.pop();
            }
            Some(extra) => {
                path.push(key.clone());
                walk(extra, item, path, out);
                path.pop();
            }
            None => {}
        }
    }
}

fn push(out: &mut Vec<SchemaError>, path: &[String], message: &str) {
    out.push(SchemaError {
        path: path.to_vec(),
        message: message.to_string(),
    });
}
