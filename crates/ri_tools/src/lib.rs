//! Ri's built-in tools: read, write, edit and bash, with Pi's result and error strings.
//!
//! Written in the subset of Rust that both rustc and Rattle's Rust dialect accept.
//! The rules are in docs/research/rattle-dialect-guide.md, section 7.
//!
//! The behaviour and every string the model sees are ported from Pi (MIT, Copyright (c) 2026 Earendil
//! Inc.), `packages/coding-agent/src/core/tools/`. The text logic lives in `ri_text` and `ri_edit`,
//! processes and temp files in `ri_os`; this crate does the file-system work around them, with
//! errors worded as Node.js words them, because Pi shows the model `error.message`.
//!
//! [`run_tool`] takes arguments that the agent loop has already validated; anything that still has
//! the wrong shape becomes an error result, never a panic.

mod args;
mod bash;
mod bash_sink;
pub mod checks;
mod context;
mod edit;
pub mod file_url;
mod image;
mod js_number;
mod lookup;
mod nfd;
mod nfd_table;
pub mod node_errors;
mod nodefs;
pub mod paths;
mod read;
mod tool_paths;
mod write;

use ri_json::Json;

pub use bash::{bash_tool, bash_tool_interruptible};
pub use context::{Interrupt, NoInterrupt, ToolContext, ToolOutcome};
pub use edit::edit_tool;
pub use read::read_tool;
pub use write::write_tool;

/// The names of the tools `run_tool` knows, in the order Pi lists its default tools.
pub const TOOL_NAMES: &[&str] = &["read", "bash", "edit", "write"];

/// Runs the tool `name` with its arguments. An unknown name is Pi's `Tool <name> not found` error.
pub fn run_tool(context: &ToolContext, name: &str, arguments: &Json) -> ToolOutcome {
    run_tool_interruptible(context, name, arguments, &mut NoInterrupt)
}

/// `run_tool`, with an `Interrupt` that can abort a running `bash` command.
pub fn run_tool_interruptible(
    context: &ToolContext,
    name: &str,
    arguments: &Json,
    interrupt: &mut dyn Interrupt,
) -> ToolOutcome {
    match name {
        "read" => read_tool(context, arguments),
        "write" => write_tool(context, arguments),
        "edit" => edit_tool(context, arguments),
        "bash" => bash_tool_interruptible(context, arguments, interrupt),
        _ => ToolOutcome::error(format!("Tool {name} not found")),
    }
}

#[cfg(test)]
mod tests {
    use crate::checks;

    /// Runs every check of this crate. The same checks run in the Rattle build through `ri_selftest`.
    #[test]
    fn checks_pass() {
        let mut failures: Vec<String> = Vec::new();
        for name in checks::NAMES {
            match checks::run(name) {
                Some(Ok(())) => println!("ri_tools check {name}: ok"),
                Some(Err(message)) => failures.push(format!("{name}: {message}")),
                None => failures.push(format!("{name}: listed in NAMES but not handled by run()")),
            }
        }
        assert!(failures.is_empty(), "{} check(s) failed:\n{}", failures.len(), failures.join("\n"));
    }
}
