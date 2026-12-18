//! The `edit` tool: the file I/O around `ri_edit`.
//!
//! Behaviour and strings ported from Pi's `packages/coding-agent/src/core/tools/edit.ts` (MIT,
//! Copyright (c) 2026 Earendil Inc.):
//! 1. Normalise the arguments (`prepareEditArguments`): `edits` may be an array, one edit object, a
//!    JSON string holding either, or absent with the legacy top-level `oldText`/`newText`. What is
//!    left must be an array of `{oldText, newText}` strings (else Pi's schema error) with at least one
//!    element (else Pi's "edits must contain at least one replacement").
//! 2. Find the file among the path's spellings and check it for reading and writing; a failure is
//!    `Could not edit file: <spelling>. Error code: <CODE>.`.
//! 3. Read it (Node's error text if that fails), run `ri_edit::apply_edits`, and write the result
//!    back only on success. Messages name the spelling found.

use ri_edit::{Edit, EditsArg};
use ri_json::Json;

use crate::args;
use crate::context::{ToolContext, ToolOutcome};
use crate::lookup::{FileLookup, find_file};
use crate::node_errors::NodeError;
use crate::nodefs::{self, AccessMode};
use crate::paths::read_candidates;
use crate::tool_paths::{as_str, cwd_text, home_text};

const TOOL: &str = "edit";

/// Runs `edit` with `{path, edits}` (or the forms `prepareEditArguments` accepts).
pub fn edit_tool(context: &ToolContext, arguments: &Json) -> ToolOutcome {
    match run(context, arguments) {
        Ok(text) => ToolOutcome::ok(text),
        Err(text) => ToolOutcome::error(text),
    }
}

fn run(context: &ToolContext, arguments: &Json) -> Result<String, String> {
    args::check_object(TOOL, arguments)?;
    let path = args::required_string(TOOL, arguments, "path")?;
    let edits = prepared_edits(arguments)?;
    let cwd = cwd_text(context)?;
    let home = home_text(context);
    let candidates = read_candidates(path, cwd.as_str(), as_str(&home))?;
    if let Some(written) = candidates.first() {
        nodefs::realpath_check(written.absolute.as_str()).map_err(|e: NodeError| e.message)?;
    }
    let candidate = match find_file(&candidates, AccessMode::ReadWrite) {
        FileLookup::Found(candidate) => candidate,
        FileLookup::Failed(candidate, error) => {
            return Err(format!("Could not edit file: {}. Error code: {}.", candidate.spelling, error.code));
        }
    };
    let shown = candidate.spelling.as_str();
    let absolute = candidate.absolute.as_str();
    let bytes = nodefs::read_file(absolute).map_err(|e: NodeError| e.message)?;
    let raw = String::from_utf8_lossy(bytes.as_slice()).into_owned();
    let outcome = ri_edit::apply_edits(raw.as_str(), shown, edits.as_slice())?;
    nodefs::write_file(absolute, outcome.new_content.as_bytes()).map_err(|e: NodeError| e.message)?;
    Ok(ri_edit::success_message(shown, outcome.replaced))
}

/// Step 1 of the module documentation: the edits, or the error the model sees.
fn prepared_edits(arguments: &Json) -> Result<Vec<Edit>, String> {
    let edits_arg = match arguments.get("edits") {
        None | Some(Json::Null) => EditsArg::Absent,
        Some(Json::String(text)) => match ri_json::parse_str(text.as_str()) {
            Ok(parsed) => edits_from_value(&parsed, arguments)?,
            Err(_) => EditsArg::Other,
        },
        Some(value) => edits_from_value(value, arguments)?,
    };
    let legacy_old = args::optional_string(arguments, "oldText");
    let legacy_new = args::optional_string(arguments, "newText");
    match ri_edit::prepare_edit_arguments(edits_arg, legacy_old, legacy_new) {
        EditsArg::List(list) => ri_edit::validate_edit_input(EditsArg::List(list)),
        EditsArg::Absent => Err(args::validation_error(TOOL, "edits", "missing", arguments)),
        _ => {
            let got = arguments.get("edits").map(|v: &Json| v.type_name()).unwrap_or("undefined");
            Err(args::validation_error(TOOL, "edits", format!("expected array, got {got}").as_str(), arguments))
        }
    }
}

/// `edits` (or the value parsed from an `edits` string) as an `EditsArg`. An array holding anything
/// but edit objects fails Pi's schema validation. A parsed string that is neither an array nor one
/// edit object stays a string in Pi (`Other`).
fn edits_from_value(value: &Json, arguments: &Json) -> Result<EditsArg, String> {
    if let Some(items) = value.as_array() {
        let mut list: Vec<Edit> = Vec::with_capacity(items.len());
        for (index, item) in items.iter().enumerate() {
            list.push(edit_item(item, index, arguments)?);
        }
        return Ok(EditsArg::List(list));
    }
    match single_edit(value) {
        Some(edit) => Ok(EditsArg::One(edit)),
        None => Ok(EditsArg::Other),
    }
}

/// Pi's `isSingleEditInput`: an object whose `oldText` and `newText` are strings.
fn single_edit(value: &Json) -> Option<Edit> {
    value.as_object()?;
    let old_text = value.get("oldText")?.as_str()?;
    let new_text = value.get("newText")?.as_str()?;
    Some(Edit::new(old_text, new_text))
}

fn edit_item(item: &Json, index: usize, arguments: &Json) -> Result<Edit, String> {
    if item.as_object().is_none() {
        let problem = format!("expected object, got {}", item.type_name());
        return Err(args::validation_error(TOOL, format!("edits.{index}").as_str(), problem.as_str(), arguments));
    }
    let old_text = edit_field(item, index, "oldText", arguments)?;
    let new_text = edit_field(item, index, "newText", arguments)?;
    Ok(Edit::new(old_text, new_text))
}

fn edit_field<'a>(item: &'a Json, index: usize, field: &str, arguments: &Json) -> Result<&'a str, String> {
    let at = format!("edits.{index}.{field}");
    match item.get(field) {
        Some(Json::String(text)) => Ok(text.as_str()),
        None | Some(Json::Null) => Err(args::validation_error(TOOL, at.as_str(), "missing", arguments)),
        Some(other) => {
            let problem = format!("expected string, got {}", other.type_name());
            Err(args::validation_error(TOOL, at.as_str(), problem.as_str(), arguments))
        }
    }
}
