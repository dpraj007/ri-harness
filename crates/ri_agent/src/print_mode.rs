//! Pi's print mode (`-p`, text output) as a pure function of the finished transcript
//! (`packages/coding-agent/src/modes/print-mode.ts`).
//!
//! Only the last message counts. An assistant message that stopped with `Error` or `Aborted` puts its
//! error text (or `Request <reason>`) on stderr and exits 1. Otherwise each of its text blocks is
//! written to stdout followed by a newline, and a final `Length` stop adds Pi's truncation notice on
//! stderr and exits 1. Anything else prints nothing and exits 0.

use crate::types::{Block, Message, StopReason};

/// What print mode writes and how it exits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrintOutput {
    pub stdout: String,
    pub stderr: String,
    pub exit_code: i32,
}

/// The notice for a final response cut off by the output limit.
pub const TRUNCATED_NOTICE: &str =
    "Response was truncated: the model reached its output token limit.";

/// Print mode's output for a finished transcript.
pub fn print_output(messages: &[Message]) -> PrintOutput {
    let mut output = PrintOutput {
        stdout: String::new(),
        stderr: String::new(),
        exit_code: 0,
    };
    let Some(Message::Assistant(last)) = messages.last() else {
        return output;
    };
    if matches!(last.stop_reason, StopReason::Error | StopReason::Aborted) {
        let text = match last.error_message.as_deref() {
            Some(message) if !message.is_empty() => message.to_string(),
            _ => format!("Request {}", last.stop_reason.pi_name()),
        };
        output.stderr.push_str(text.as_str());
        output.stderr.push('\n');
        output.exit_code = 1;
        return output;
    }
    for block in &last.blocks {
        if let Block::Text(text) = block {
            output.stdout.push_str(text.as_str());
            output.stdout.push('\n');
        }
    }
    if last.stop_reason == StopReason::Length {
        output.stderr.push_str(TRUNCATED_NOTICE);
        output.stderr.push('\n');
        output.exit_code = 1;
    }
    output
}
