//! The text the `bash` tool returns, without running anything.
//!
//! Ported from Pi's `packages/coding-agent/src/core/tools/bash.ts` (MIT, Copyright (c) 2026 Earendil
//! Inc.): `formatOutput`, `appendStatus`, the status texts, and the errors that `exec` throws. Pi throws
//! timeouts, aborts and missing exit codes as errors; the agent loop turns a thrown error into an error
//! result whose text is the message, which is what `BashText` holds.

use crate::output_tail::OutputTail;
use crate::size::format_size;
use crate::truncate::{DEFAULT_MAX_BYTES, TruncatedBy, TruncationResult};

/// Pi's error for a timeout that is not a positive finite number.
pub const INVALID_TIMEOUT_ERROR: &str = "Invalid timeout: must be a finite number of seconds";
/// Pi's error for a timeout over `MAX_TIMEOUT_MS` (2^31 - 1 ms).
pub const TIMEOUT_TOO_LARGE_ERROR: &str = "Invalid timeout: maximum is 2147483.647 seconds";
const MAX_TIMEOUT_MS: f64 = 2_147_483_647.0;

/// Where the full output went once it was truncated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FullOutputFile {
    /// The file the full output was saved to.
    Saved(String),
    /// Why it could not be saved (Pi shows the error's message).
    Failed(String),
}

/// The shell had exited before the timeout; only background processes kept the output open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShellExit {
    pub exit_code: i32,
    /// Milliseconds from spawn to the shell's exit. Pi shows them as seconds rounded to 0.1.
    pub after_millis: u64,
}

/// How the command ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BashEnd {
    /// The shell exited with this code (128 + signal number when a signal killed it).
    Exited(i32),
    /// The process ended without an exit code.
    NoExitCode,
    /// The timeout fired. `seconds` is the timeout argument as JavaScript prints the number
    /// (`String(timeout)`: `5`, `0.3`).
    TimedOut {
        seconds: String,
        shell_exit: Option<ShellExit>,
    },
    /// The tool call was aborted.
    Aborted,
    /// `exec` failed with this message before or while running (missing working directory, invalid
    /// timeout, spawn failure). Pi shows only the message.
    Failed(String),
}

/// The text the model sees and whether the result is an error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BashText {
    pub text: String,
    pub is_error: bool,
}

/// Pi's check of the `timeout` argument (`resolveTimeoutMs`). Returns the timeout in milliseconds.
pub fn timeout_millis(seconds: f64) -> Result<f64, String> {
    if !seconds.is_finite() || seconds <= 0.0 {
        return Err(INVALID_TIMEOUT_ERROR.to_string());
    }
    let millis = seconds * 1000.0;
    if millis > MAX_TIMEOUT_MS {
        return Err(TIMEOUT_TOO_LARGE_ERROR.to_string());
    }
    Ok(millis)
}

/// Pi's error when the working directory is missing.
pub fn working_directory_missing(cwd: &str) -> String {
    format!("Working directory does not exist: {cwd}\nCannot execute bash commands.")
}

/// Pi's `appendStatus`: `text ? text + "\n\n" + status : status`.
pub fn append_status(text: &str, status: &str) -> String {
    if text.is_empty() {
        status.to_string()
    } else {
        format!("{text}\n\n{status}")
    }
}

/// Pi's `formatOutput`: the output (or `empty_text`) and, when truncated, the notice.
/// `file` is `None` only if no file was ever started; Pi then prints `undefined` as the path.
pub fn format_output(
    snapshot: &TruncationResult,
    last_line_bytes: usize,
    file: Option<&FullOutputFile>,
    empty_text: &str,
) -> String {
    let mut text = if snapshot.content.is_empty() {
        empty_text.to_string()
    } else {
        snapshot.content.clone()
    };
    if !snapshot.truncated {
        return text;
    }
    let full_output = match file {
        Some(FullOutputFile::Failed(error)) => format!("Could not save the full output: {error}"),
        Some(FullOutputFile::Saved(path)) => format!("Full output: {path}"),
        None => "Full output: undefined".to_string(),
    };
    // Signed, as in JavaScript, so a snapshot built by hand cannot underflow.
    let start_line = snapshot.total_lines as i64 - snapshot.output_lines as i64 + 1;
    let end_line = snapshot.total_lines;
    if snapshot.last_line_partial {
        text.push_str(&format!(
            "\n\n[Showing last {} of line {start_line} (line is {}). {full_output}]",
            format_size(snapshot.output_bytes),
            format_size(last_line_bytes),
        ));
    } else if snapshot.truncated_by == Some(TruncatedBy::Lines) {
        text.push_str(&format!(
            "\n\n[Showing lines {start_line}-{end_line} of {end_line}. {full_output}]"
        ));
    } else {
        text.push_str(&format!(
            "\n\n[Showing lines {start_line}-{end_line} of {end_line} ({} limit). {full_output}]",
            format_size(DEFAULT_MAX_BYTES),
        ));
    }
    text
}

/// Pi's `Math.round(ms / 100) / 10` printed as a JavaScript number.
fn rounded_seconds(millis: u64) -> String {
    let tenths = millis.saturating_add(50) / 100;
    let fraction = tenths % 10;
    if fraction == 0 {
        format!("{}", tenths / 10)
    } else {
        format!("{}.{fraction}", tenths / 10)
    }
}

fn timeout_status(seconds: &str, shell_exit: Option<&ShellExit>) -> String {
    let mut status = format!("Command timed out after {seconds} seconds");
    if let Some(exit) = shell_exit {
        status.push_str(&format!(
            ". The shell exited with code {} after {} seconds, but background processes it started kept writing output until the timeout.",
            exit.exit_code,
            rounded_seconds(exit.after_millis),
        ));
    }
    status
}

/// The text Pi's bash tool returns once the output in `tail` is complete (`finish` was called).
pub fn bash_output(tail: &OutputTail, file: Option<&FullOutputFile>, end: &BashEnd) -> BashText {
    let snapshot = tail.snapshot();
    let last_line_bytes = tail.last_line_bytes();
    let (text, is_error) = match end {
        BashEnd::Exited(code) => {
            let text = format_output(&snapshot, last_line_bytes, file, "(no output)");
            if *code == 0 {
                (text, false)
            } else {
                (
                    append_status(&text, &format!("Command exited with code {code}")),
                    true,
                )
            }
        }
        BashEnd::NoExitCode => {
            let text = format_output(&snapshot, last_line_bytes, file, "(no output)");
            (
                append_status(&text, "Command terminated without an exit code"),
                true,
            )
        }
        BashEnd::Aborted => {
            let text = format_output(&snapshot, last_line_bytes, file, "");
            (append_status(&text, "Command aborted"), true)
        }
        BashEnd::TimedOut {
            seconds,
            shell_exit,
        } => {
            let text = format_output(&snapshot, last_line_bytes, file, "");
            (
                append_status(&text, &timeout_status(seconds, shell_exit.as_ref())),
                true,
            )
        }
        BashEnd::Failed(message) => (message.clone(), true),
    };
    BashText { text, is_error }
}

/// `bash_output` for output that is already complete in memory (it is decoded as Pi decodes the
/// stream, so a leading byte order mark is dropped).
pub fn bash_output_for_bytes(
    output: &[u8],
    file: Option<&FullOutputFile>,
    end: &BashEnd,
) -> BashText {
    let mut tail = OutputTail::default();
    // A fresh tail is never finished, so push cannot fail.
    let _ = tail.push(output);
    tail.finish();
    bash_output(&tail, file, end)
}
