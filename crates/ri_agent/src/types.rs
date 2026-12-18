//! The conversation model: what the agent loop keeps, what requests are built from and what print
//! mode reads. Mirrors Pi's `AssistantMessage`, `ToolResultMessage` and user messages, reduced to the
//! fields that reach a request or the output.

use ri_json::Json;

/// Why an assistant turn ended (Pi's `StopReason`, without its transient "pending").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopReason {
    /// `end_turn`, `pause_turn` or `stop_sequence`.
    Stop,
    /// `max_tokens`: the output was cut off.
    Length,
    /// `tool_use`.
    ToolUse,
    /// A provider, transport or stream error. `AssistantMessage::error_message` says what.
    Error,
    /// The request was cancelled.
    Aborted,
}

impl StopReason {
    /// Pi's name for the stop reason, as print mode words `Request ${stopReason}`.
    pub fn pi_name(self) -> &'static str {
        match self {
            StopReason::Stop => "stop",
            StopReason::Length => "length",
            StopReason::ToolUse => "toolUse",
            StopReason::Error => "error",
            StopReason::Aborted => "aborted",
        }
    }
}

/// Token counts reported by the provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Usage {
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
}

/// One content block of an assistant message.
#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    Text(String),
    Thinking {
        text: String,
        signature: String,
    },
    /// Opaque reasoning the provider returns encrypted; replayed as `redacted_thinking`.
    RedactedThinking {
        data: String,
    },
    ToolCall {
        id: String,
        name: String,
        /// The parsed arguments; `{}` when they were malformed.
        arguments: Json,
        /// Pi's `argumentsError`: set when the streamed arguments were not a JSON object.
        arguments_error: Option<String>,
    },
}

/// One model turn.
#[derive(Debug, Clone, PartialEq)]
pub struct AssistantMessage {
    pub blocks: Vec<Block>,
    pub stop_reason: StopReason,
    /// Set for `Error` (and possibly `Aborted`): the text Pi shows on stderr.
    pub error_message: Option<String>,
    pub usage: Usage,
    /// The provider's `retry-after` hint in milliseconds, for a failed response that carried one.
    /// Used only to schedule a retry; it is never sent back.
    pub retry_after_ms: Option<u64>,
}

impl AssistantMessage {
    /// An empty message that failed with `message`, as a transport error is reported.
    pub fn error(message: &str) -> AssistantMessage {
        AssistantMessage {
            blocks: Vec::new(),
            stop_reason: StopReason::Error,
            error_message: Some(message.to_string()),
            usage: Usage::default(),
            retry_after_ms: None,
        }
    }

    /// An empty message for a cancelled request.
    pub fn aborted(message: &str) -> AssistantMessage {
        AssistantMessage {
            blocks: Vec::new(),
            stop_reason: StopReason::Aborted,
            error_message: Some(message.to_string()),
            usage: Usage::default(),
            retry_after_ms: None,
        }
    }

    /// The tool-call blocks, in the order the model issued them.
    pub fn tool_call_count(&self) -> usize {
        let mut count = 0usize;
        for block in &self.blocks {
            if matches!(block, Block::ToolCall { .. }) {
                count += 1;
            }
        }
        count
    }
}

/// The result of one tool call, as it is sent back to the model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolResult {
    pub tool_call_id: String,
    pub tool_name: String,
    pub text: String,
    pub is_error: bool,
}

/// What a tool implementation returns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolOutcome {
    pub text: String,
    pub is_error: bool,
}

impl ToolOutcome {
    pub fn ok(text: &str) -> ToolOutcome {
        ToolOutcome {
            text: text.to_string(),
            is_error: false,
        }
    }

    pub fn error(text: &str) -> ToolOutcome {
        ToolOutcome {
            text: text.to_string(),
            is_error: true,
        }
    }
}

/// One entry of the transcript.
#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    User(String),
    Assistant(AssistantMessage),
    ToolResult(ToolResult),
}
