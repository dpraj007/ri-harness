//! What happens to a tool call before its tool runs, as in Pi's `prepareToolCall`
//! (`packages/agent/src/agent-loop.ts`) and `validateToolArguments` (`packages/ai/src/utils/validation.ts`):
//! find the tool, let it normalise its arguments, reject malformed arguments, coerce, check.
//! The error texts are Pi's.

pub mod prepare;
pub mod schema;

use ri_json::{Json, to_string_pretty};

use crate::tool_specs::ToolSpec;
use crate::validation::prepare::prepare_arguments;
use crate::validation::schema::{coerce, schema_errors};

/// `Tool ${name} not found`.
pub fn tool_not_found(name: &str) -> String {
    format!("Tool {name} not found")
}

/// Prepares and validates one call. `arguments` is the call's argument value in the transcript: like
/// Pi's edit tool, preparation may rewrite it in place. Returns the coerced arguments to run the tool
/// with, or the error text that becomes the call's result.
pub fn prepare_tool_call(
    tools: &[ToolSpec],
    name: &str,
    arguments: &mut Json,
    arguments_error: Option<&str>,
) -> Result<Json, String> {
    let Some(tool) = tools.iter().find(|tool: &&ToolSpec| tool.name == name) else {
        return Err(tool_not_found(name));
    };
    let prepared = match prepare_arguments(name, arguments) {
        Some(replacement) => replacement,
        None => arguments.clone(),
    };
    validate_arguments(tool, &prepared, arguments_error)
}

/// Pi's `validateToolArguments`: malformed arguments are reported as such; otherwise the arguments
/// are coerced and checked against the tool's schema.
pub fn validate_arguments(
    tool: &ToolSpec,
    arguments: &Json,
    arguments_error: Option<&str>,
) -> Result<Json, String> {
    if let Some(error) = arguments_error {
        return Err(format!(
            "Invalid arguments for tool \"{}\": {}",
            tool.name, error
        ));
    }
    let coerced = coerce(arguments.clone(), &tool.input_schema);
    let errors = schema_errors(&coerced, &tool.input_schema);
    if errors.is_empty() {
        return Ok(coerced);
    }
    let lines: Vec<String> = errors
        .iter()
        .map(|error: &schema::SchemaError| {
            format!("  - {}: {}", error.display_path(), error.message)
        })
        .collect();
    Err(format!(
        "Validation failed for tool \"{}\":\n{}\n\nReceived arguments:\n{}",
        tool.name,
        lines.join("\n"),
        to_string_pretty(arguments)
    ))
}
