//! The four built-in tool definitions, as Pi 1.10.0 sends them to the model.
//!
//! Names, descriptions and input schemas are copied from the recorded request bodies in
//! `tests/faux/golden/pi` (Pi's TypeBox schemas rendered to JSON Schema, with TypeBox's key order:
//! the `edits` item schema lists `required` before `properties`). A check compares them byte for byte.
//! They are built by a function rather than held in a table: statics may only hold literals.

use ri_json::Json;

/// A tool as the model sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    pub input_schema: Json,
}

const READ_DESCRIPTION: &str = "Read the contents of a file. Supports text files and images (jpg, png, gif, webp, bmp). Images are sent as attachments. For text files, output is truncated to 2000 lines or 50KB (whichever is hit first). Use offset/limit for large files. When you need the full file, continue with offset until complete.";
const BASH_DESCRIPTION: &str = "Execute a bash command in the current working directory. Returns stdout and stderr. Output is truncated to last 2000 lines or 50KB (whichever is hit first). If truncated, full output is saved to a temp file. Optionally provide a timeout in seconds.";
const EDIT_DESCRIPTION: &str = "Edit a single file using exact text replacement. Every edits[].oldText must match a unique, non-overlapping region of the original file. If two changes affect the same block or nearby lines, merge them into one edit instead of emitting overlapping edits. Do not include large unchanged regions just to connect distant changes.";
const WRITE_DESCRIPTION: &str = "Write content to a file. Creates the file if it doesn't exist, overwrites if it does. Automatically creates parent directories.";

const PATH_READ: &str = "Path to the file to read (relative or absolute)";
const PATH_EDIT: &str = "Path to the file to edit (relative or absolute)";
const PATH_WRITE: &str = "Path to the file to write (relative or absolute)";
const EDITS_DESCRIPTION: &str = "One or more targeted replacements. Each edit is matched against the original file, not incrementally. Do not include overlapping or nested edits. If two changes touch the same block or nearby lines, merge them into one edit instead.";
const OLD_TEXT_DESCRIPTION: &str = "Exact text for one targeted replacement. It must be unique in the original file and must not overlap with any other edits[].oldText in the same call.";

/// `read`, `bash`, `edit`, `write`: Pi's default active set, in the order Pi sends them.
pub fn builtin_tools() -> Vec<ToolSpec> {
    vec![read_tool(), bash_tool(), edit_tool(), write_tool()]
}

/// The built-in tool called `name`, if there is one.
pub fn builtin_tool(name: &str) -> Option<ToolSpec> {
    match name {
        "read" => Some(read_tool()),
        "bash" => Some(bash_tool()),
        "edit" => Some(edit_tool()),
        "write" => Some(write_tool()),
        _ => None,
    }
}

fn read_tool() -> ToolSpec {
    let properties = object(vec![
        ("path", typed("string", PATH_READ)),
        (
            "offset",
            typed("number", "Line number to start reading from (1-indexed)"),
        ),
        ("limit", typed("number", "Maximum number of lines to read")),
    ]);
    spec("read", READ_DESCRIPTION, properties, &["path"])
}

fn bash_tool() -> ToolSpec {
    let properties = object(vec![
        ("command", typed("string", "Shell command to execute")),
        (
            "timeout",
            typed(
                "number",
                "Timeout in seconds (optional, no default timeout)",
            ),
        ),
    ]);
    spec("bash", BASH_DESCRIPTION, properties, &["command"])
}

fn edit_tool() -> ToolSpec {
    let item = object(vec![
        ("type", Json::string("object")),
        ("required", strings(&["oldText", "newText"])),
        (
            "properties",
            object(vec![
                ("oldText", typed("string", OLD_TEXT_DESCRIPTION)),
                (
                    "newText",
                    typed("string", "Replacement text for this targeted edit."),
                ),
            ]),
        ),
    ]);
    let edits = object(vec![
        ("type", Json::string("array")),
        ("items", item),
        ("description", Json::string(EDITS_DESCRIPTION)),
    ]);
    let properties = object(vec![("path", typed("string", PATH_EDIT)), ("edits", edits)]);
    spec("edit", EDIT_DESCRIPTION, properties, &["path", "edits"])
}

fn write_tool() -> ToolSpec {
    let properties = object(vec![
        ("path", typed("string", PATH_WRITE)),
        ("content", typed("string", "Content to write to the file")),
    ]);
    spec("write", WRITE_DESCRIPTION, properties, &["path", "content"])
}

fn spec(name: &str, description: &str, properties: Json, required: &[&str]) -> ToolSpec {
    ToolSpec {
        name: name.to_string(),
        description: description.to_string(),
        input_schema: object(vec![
            ("type", Json::string("object")),
            ("properties", properties),
            ("required", strings(required)),
        ]),
    }
}

fn typed(kind: &str, description: &str) -> Json {
    object(vec![
        ("type", Json::string(kind)),
        ("description", Json::string(description)),
    ])
}

fn object(members: Vec<(&str, Json)>) -> Json {
    let mut out: Vec<(String, Json)> = Vec::with_capacity(members.len());
    for (key, value) in members {
        out.push((key.to_string(), value));
    }
    Json::Object(out)
}

fn strings(items: &[&str]) -> Json {
    let mut out: Vec<Json> = Vec::with_capacity(items.len());
    for item in items {
        out.push(Json::string(item));
    }
    Json::Array(out)
}
