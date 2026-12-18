//! Tool-specific argument normalisation that runs before validation (Pi's `prepareArguments`).
//!
//! Only `edit` has one (`prepareEditArguments` in `packages/coding-agent/src/core/tools/edit.ts`): an
//! `edits` sent as a JSON string is parsed, a single edit object becomes a one-element array, and a
//! legacy top-level `oldText`/`newText` pair is appended to `edits`. Pi rewrites `edits` in the call's
//! own arguments, so the rewritten form is what later requests replay; the legacy pair produces a new
//! object and leaves the transcript's copy as it is. Both are reproduced.

use ri_json::Json;

use crate::js::json::js_parse;

/// Normalises `arguments` in place for tool `name`. Returns a separate value to validate when the
/// tool builds a new object (the legacy edit form); `None` means validate `arguments` itself.
pub fn prepare_arguments(name: &str, arguments: &mut Json) -> Option<Json> {
    if name == "edit" {
        prepare_edit(arguments)
    } else {
        None
    }
}

fn is_single_edit(value: &Json) -> bool {
    matches!(value, Json::Object(_))
        && matches!(value.get("oldText"), Some(Json::String(_)))
        && matches!(value.get("newText"), Some(Json::String(_)))
}

fn prepare_edit(arguments: &mut Json) -> Option<Json> {
    if !matches!(arguments, Json::Object(_)) {
        return None;
    }
    let replacement: Option<Json> = match arguments.get("edits") {
        Some(Json::String(text)) => match js_parse(text.as_str()) {
            Ok(parsed @ Json::Array(_)) => Some(parsed),
            Ok(parsed) if is_single_edit(&parsed) => Some(Json::Array(vec![parsed])),
            _ => None,
        },
        Some(single) if is_single_edit(single) => Some(Json::Array(vec![single.clone()])),
        _ => None,
    };
    if let Some(edits) = replacement {
        arguments.set("edits", edits);
    }
    let old_text = arguments
        .get("oldText")
        .and_then(|v: &Json| v.as_str())?
        .to_string();
    let new_text = arguments
        .get("newText")
        .and_then(|v: &Json| v.as_str())?
        .to_string();
    let mut edits: Vec<Json> = match arguments.get("edits") {
        Some(Json::Array(items)) => items.clone(),
        _ => Vec::new(),
    };
    edits.push(Json::Object(vec![
        (String::from("oldText"), Json::String(old_text)),
        (String::from("newText"), Json::String(new_text)),
    ]));
    let mut rest: Vec<(String, Json)> = Vec::new();
    if let Some(members) = arguments.as_object() {
        for (key, value) in members {
            if key != "oldText" && key != "newText" {
                rest.push((key.clone(), value.clone()));
            }
        }
    }
    let mut prepared = Json::Object(rest);
    prepared.set("edits", Json::Array(edits));
    Some(prepared)
}
