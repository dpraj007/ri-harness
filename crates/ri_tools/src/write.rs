//! The `write` tool.
//!
//! Behaviour and strings ported from Pi's `packages/coding-agent/src/core/tools/write.ts` and
//! `file-mutation-queue.ts` (MIT, Copyright (c) 2026 Earendil Inc.). The path is used as written
//! (no other spellings). Calls in Pi's order, each with Node's error text: `realpath` (the mutation
//! queue's key; only a failure other than "missing" is an error), `mkdir -p` of the parent, then
//! `writeFile`. The success text names the path as the model gave it, with no full stop.
//!
//! Pi serialises writes and edits of one file through a queue because it runs tool calls in
//! parallel. These functions are synchronous; a caller that runs tools on several threads must not
//! run two mutations of one file at once.

use ri_json::Json;

use crate::args;
use crate::context::{ToolContext, ToolOutcome};
use crate::node_errors::NodeError;
use crate::nodefs;
use crate::paths::{dirname, resolve_to_cwd};
use crate::tool_paths::{as_str, cwd_text, home_text};

const TOOL: &str = "write";

/// Runs `write` with `{path, content}`.
pub fn write_tool(context: &ToolContext, arguments: &Json) -> ToolOutcome {
    match run(context, arguments) {
        Ok(text) => ToolOutcome::ok(text),
        Err(text) => ToolOutcome::error(text),
    }
}

fn run(context: &ToolContext, arguments: &Json) -> Result<String, String> {
    args::check_object(TOOL, arguments)?;
    let path = args::required_string(TOOL, arguments, "path")?;
    let content = args::required_string(TOOL, arguments, "content")?;
    let cwd = cwd_text(context)?;
    let home = home_text(context);
    let absolute = resolve_to_cwd(path, cwd.as_str(), as_str(&home))?;
    let message = |e: NodeError| e.message;
    nodefs::realpath_check(absolute.as_str()).map_err(message)?;
    nodefs::mkdir_recursive(dirname(absolute.as_str()).as_str()).map_err(message)?;
    nodefs::write_file(absolute.as_str(), content.as_bytes()).map_err(message)?;
    Ok(format!("Successfully wrote to {path}"))
}
