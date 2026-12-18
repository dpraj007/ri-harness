//! The `bash` tool.
//!
//! Behaviour and strings ported from Pi's `packages/coding-agent/src/core/tools/bash.ts` and
//! `src/utils/shell.ts` (MIT, Copyright (c) 2026 Earendil Inc.), in Pi's order:
//! 1. `timeout` is checked (`ri_text::timeout_millis`); an invalid one is the error.
//! 2. An interrupt that has already fired gives "Command aborted".
//! 3. A missing working directory gives Pi's "Working directory does not exist" text.
//! 4. `<shell> -c <command>` runs (`ri_os::shell_command`: `/bin/bash`, else `bash`, else `sh`; its
//!    own process group; stdin from /dev/null; stdout and stderr merged in arrival order) with
//!    exactly `ToolContext::env`. Output streams into `BashSink`.
//! 5. How it ended maps to `ri_text::BashEnd`, and `ri_text::bash_output` builds the text.
//!
//! The timeout's seconds are printed as JavaScript's `String(timeout)` would (`5`, `0.05`, `1e-7`),
//! from the JSON number's own digits (see `js_number.rs`). `ri_os` waits in whole milliseconds, so a
//! fractional millisecond count is truncated, with at least 1 ms (Node's `setTimeout` also waits at
//! least 1 ms).
//!
//! `ri_os` cannot set a child's working directory: Ri never changes its own, so the command runs in
//! the process's current directory. When `ToolContext::cwd` names another directory (an embedding
//! caller, or the checks), the command is prefixed on the same line with
//! `cd -- '<cwd>' || exit; ` so that it still runs there; this keeps line numbers in the shell's
//! error messages as they would be, but a syntax error message that quotes the line shows the prefix.
//!
//! `ri_os::run` returns only once the shell has been reaped and its output pipes are closed (on a
//! timeout or an interrupt it kills the whole process group first), so no command is left running
//! behind a result, as in Pi.

use std::time::Duration;

use ri_json::Json;
use ri_os::{Exit, OsError};
use ri_text::{BashEnd, ShellExit};

use crate::args::{self, NumberArg};
use crate::bash_sink::BashSink;
use crate::context::{Interrupt, NoInterrupt, ToolContext, ToolOutcome};
use crate::js_number::js_number_text;
use crate::tool_paths::{cwd_text, path_text};

const TOOL: &str = "bash";

/// Runs `bash` with `{command, timeout?}` and no interrupt.
pub fn bash_tool(context: &ToolContext, arguments: &Json) -> ToolOutcome {
    bash_tool_interruptible(context, arguments, &mut NoInterrupt)
}

/// Runs `bash` with `{command, timeout?}`; `interrupt` can abort the command while it runs.
pub fn bash_tool_interruptible(context: &ToolContext, arguments: &Json, interrupt: &mut dyn Interrupt) -> ToolOutcome {
    match run(context, arguments, interrupt) {
        Ok(text) => text,
        Err(text) => ToolOutcome::error(text),
    }
}

fn run(context: &ToolContext, arguments: &Json, interrupt: &mut dyn Interrupt) -> Result<ToolOutcome, String> {
    args::check_object(TOOL, arguments)?;
    let command = args::required_string(TOOL, arguments, "command")?;
    let timeout = args::optional_number(TOOL, arguments, "timeout")?;
    let limit = match &timeout {
        Some(number) => Some(timeout_duration(number)?),
        None => None,
    };
    if interrupt.ri_tools_interrupted() {
        return Ok(finished(&no_output(), None, &BashEnd::Aborted));
    }
    let cwd = cwd_text(context)?;
    if std::fs::metadata(cwd.as_str()).is_err() {
        return Err(ri_text::working_directory_missing(cwd.as_str()));
    }
    let full_command = command_in(cwd.as_str(), command);
    let spawn = ri_os::shell_command(full_command.as_str(), context.env.clone(), limit);
    let mut sink = BashSink::new(interrupt);
    let result = ri_os::run(&spawn, &mut sink);
    let (tail, file) = sink.finish();
    let end = match result {
        Ok(exit) => bash_end(&exit, timeout.as_ref()),
        Err(error) => BashEnd::Failed(spawn_error(&error)),
    };
    Ok(finished(&tail, file.as_ref(), &end))
}

fn no_output() -> ri_text::OutputTail {
    let mut tail = ri_text::OutputTail::default();
    tail.finish();
    tail
}

fn finished(tail: &ri_text::OutputTail, file: Option<&ri_text::FullOutputFile>, end: &BashEnd) -> ToolOutcome {
    let text = ri_text::bash_output(tail, file, end);
    ToolOutcome { text: text.text, is_error: text.is_error }
}

/// Pi's `resolveTimeoutMs` and the wait `ri_os` gets for it.
fn timeout_duration(timeout: &NumberArg) -> Result<Duration, String> {
    let seconds = timeout.value.unwrap_or(if timeout.text.starts_with('-') { f64::NEG_INFINITY } else { f64::INFINITY });
    let millis = ri_text::timeout_millis(seconds)?;
    let whole = millis.trunc() as u64;
    Ok(Duration::from_millis(whole.max(1)))
}

/// The command, run in `cwd` when that is not the process's current directory (module docs).
fn command_in(cwd: &str, command: &str) -> String {
    if is_current_directory(cwd) {
        return command.to_string();
    }
    format!("cd -- {} || exit; {command}", shell_quote(cwd))
}

fn is_current_directory(cwd: &str) -> bool {
    let Ok(current) = std::env::current_dir() else {
        return false;
    };
    let here = std::fs::canonicalize(current.as_path()).ok().and_then(|p: std::path::PathBuf| path_text(p.as_path()));
    let there = std::fs::canonicalize(cwd).ok().and_then(|p: std::path::PathBuf| path_text(p.as_path()));
    match (here, there) {
        (Some(here), Some(there)) => here == there,
        _ => false,
    }
}

/// `text` in single quotes for a POSIX shell.
fn shell_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

/// `ri_os::Exit` as Pi's outcomes. An abort wins over a timeout, as in Pi.
fn bash_end(exit: &Exit, timeout: Option<&NumberArg>) -> BashEnd {
    if exit.aborted {
        return BashEnd::Aborted;
    }
    let code = ri_os::shell_exit_code(exit);
    if exit.timed_out {
        let seconds = timeout.and_then(|t: &NumberArg| js_number_text(t.text.as_str(), t.value)).unwrap_or_default();
        let shell_exit = exit.child_exited_after.map(|after: Duration| ShellExit {
            // Pi's local backend reports 1 when the shell had neither a code nor a signal.
            exit_code: code.unwrap_or(1),
            after_millis: u64::try_from(after.as_millis()).unwrap_or(u64::MAX),
        });
        return BashEnd::TimedOut { seconds, shell_exit };
    }
    match code {
        Some(code) => BashEnd::Exited(code),
        None => BashEnd::NoExitCode,
    }
}

/// The error text when the shell could not be started: Node's `spawn <program> <CODE>` form for an
/// OS error, otherwise `ri_os`'s description.
pub(crate) fn spawn_error(error: &OsError) -> String {
    match error {
        OsError::Spawn { program, errno } => {
            let (code, _) = crate::node_errors::errno_text(*errno);
            format!("spawn {program} {code}")
        }
        other => other.to_string(),
    }
}
