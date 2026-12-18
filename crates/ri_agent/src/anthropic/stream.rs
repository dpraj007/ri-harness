//! Server-sent events of a Messages API stream turned into an `AssistantMessage`, following Pi's
//! `stream()` and `iterateAnthropicEvents` in `packages/ai/src/api/anthropic-messages.ts`.
//!
//! Only the six message events are read (`ping` and unknown events are skipped); an `error` event
//! ends the stream with its raw data as the error text; event data is parsed with Pi's repair step;
//! dispatch is on the payload's `type`, as in Pi. Reading a property of a missing object fails with
//! the TypeError text JavaScript would give. The first failure wins and later events are ignored.
//!
//! Deliberate difference: a `refusal` stop reads "The model declined the request", followed by the
//! `stop_details` category and explanation when present (Pi shows the explanation alone, or "The
//! model refused to complete the request").

use ri_json::Json;
use ri_wire::sse::SseEvent;

use crate::js::json::{is_truthy, js_parse_with_repair, js_string};
use crate::js::number::trim_js_whitespace;
use crate::types::{AssistantMessage, Block, StopReason, Usage};

/// Receives the text of a response as it streams. Every hook defaults to doing nothing.
pub trait StreamObserver {
    fn ri_on_text_delta(&mut self, _content_index: usize, _delta: &str) {}
    fn ri_on_thinking_delta(&mut self, _content_index: usize, _delta: &str) {}
}

/// A `StreamObserver` that ignores everything.
pub struct NoStreamObserver;

impl StreamObserver for NoStreamObserver {}

const MESSAGE_EVENTS: [&str; 6] = [
    "message_start",
    "message_delta",
    "message_stop",
    "content_block_start",
    "content_block_delta",
    "content_block_stop",
];

/// A content block whose `content_block_stop` has not arrived yet.
struct OpenBlock {
    /// The event's `index`, as JavaScript would key a `Map` with it.
    key: String,
    content_index: usize,
    /// The tool-call argument text received so far.
    arguments: Option<String>,
}

/// The state of one streamed response.
pub struct StreamState {
    blocks: Vec<Block>,
    open: Vec<OpenBlock>,
    stop_reason: Option<StopReason>,
    error_message: Option<String>,
    usage: Usage,
    saw_start: bool,
    saw_stop: bool,
    failure: Option<String>,
}

impl Default for StreamState {
    fn default() -> Self {
        StreamState::new()
    }
}

type Step = Result<(), String>;

impl StreamState {
    pub fn new() -> StreamState {
        StreamState {
            blocks: Vec::new(),
            open: Vec::new(),
            stop_reason: None,
            error_message: None,
            usage: Usage::default(),
            saw_start: false,
            saw_stop: false,
            failure: None,
        }
    }

    /// True once the stream has failed; later events are ignored.
    pub fn has_failed(&self) -> bool {
        self.failure.is_some()
    }

    /// Records a failure from outside the event stream (a transport error), unless one is recorded.
    pub fn fail(&mut self, message: &str) {
        if self.failure.is_none() {
            self.failure = Some(message.to_string());
        }
    }

    /// Takes one event.
    pub fn handle(&mut self, event: &SseEvent, observer: &mut dyn StreamObserver) {
        if self.failure.is_some() {
            return;
        }
        if event.event == "error" {
            self.failure = Some(event.data.clone());
            return;
        }
        if !MESSAGE_EVENTS.contains(&event.event.as_str()) {
            return;
        }
        let payload = match js_parse_with_repair(event.data.as_str()) {
            Ok(value) => value,
            Err(message) => {
                self.failure = Some(format!(
                    "Could not parse Anthropic SSE event {}: {}; data={}; raw={}",
                    event.event,
                    message,
                    event.data,
                    raw_lines(event)
                ));
                return;
            }
        };
        if let Err(message) = self.dispatch(&payload, observer) {
            self.failure = Some(message);
        }
    }

    fn dispatch(&mut self, event: &Json, observer: &mut dyn StreamObserver) -> Step {
        match event.get("type").and_then(|t: &Json| t.as_str()) {
            Some("message_start") => self.message_start(event),
            Some("message_stop") => {
                self.saw_stop = true;
                Ok(())
            }
            Some("content_block_start") => self.block_start(event),
            Some("content_block_delta") => self.block_delta(event, observer),
            Some("content_block_stop") => {
                self.block_stop(event);
                Ok(())
            }
            Some("message_delta") => self.message_delta(event),
            _ => Ok(()),
        }
    }

    fn message_start(&mut self, event: &Json) -> Step {
        self.saw_start = true;
        let message = event.get("message");
        read(message, "id")?;
        let usage = read(message, "usage")?;
        self.usage.input = count(read(usage, "input_tokens")?);
        self.usage.output = count(usage.and_then(|u: &Json| u.get("output_tokens")));
        self.usage.cache_read = count(usage.and_then(|u: &Json| u.get("cache_read_input_tokens")));
        self.usage.cache_write =
            count(usage.and_then(|u: &Json| u.get("cache_creation_input_tokens")));
        Ok(())
    }

    fn block_start(&mut self, event: &Json) -> Step {
        let block = event.get("content_block");
        let kind = read(block, "type")?
            .and_then(|t: &Json| t.as_str())
            .unwrap_or("");
        let text_of = |key: &str| -> String {
            block
                .and_then(|b: &Json| b.get(key))
                .map(nullish_text)
                .unwrap_or_default()
        };
        let (new_block, arguments) = match kind {
            "fallback" => {
                if !self.blocks.is_empty() {
                    return Err(String::from(
                        "Anthropic performed an unsupported mid-output model fallback",
                    ));
                }
                return Ok(());
            }
            "text" => (Block::Text(text_of("text")), None),
            "thinking" => (
                Block::Thinking {
                    text: text_of("thinking"),
                    signature: text_of("signature"),
                },
                None,
            ),
            "redacted_thinking" => (
                Block::RedactedThinking {
                    data: text_of("data"),
                },
                None,
            ),
            "tool_use" => (
                Block::ToolCall {
                    id: text_of("id"),
                    name: text_of("name"),
                    arguments: match block.and_then(|b: &Json| b.get("input")) {
                        Some(Json::Null) | None => Json::object(),
                        Some(input) => input.clone(),
                    },
                    arguments_error: None,
                },
                Some(String::new()),
            ),
            _ => return Ok(()),
        };
        self.blocks.push(new_block);
        let key = index_key(event);
        self.open.retain(|open: &OpenBlock| open.key != key);
        self.open.push(OpenBlock {
            key,
            content_index: self.blocks.len() - 1,
            arguments,
        });
        Ok(())
    }

    fn block_delta(&mut self, event: &Json, observer: &mut dyn StreamObserver) -> Step {
        let delta = event.get("delta");
        let kind = read(delta, "type")?
            .and_then(|t: &Json| t.as_str())
            .unwrap_or("");
        let key = index_key(event);
        let Some(open) = self
            .open
            .iter_mut()
            .find(|open: &&mut OpenBlock| open.key == key)
        else {
            return Ok(());
        };
        let piece = |name: &str| -> String { concat_text(delta.and_then(|d: &Json| d.get(name))) };
        let index = open.content_index;
        match (kind, self.blocks.get_mut(index)) {
            ("text_delta", Some(Block::Text(text))) => {
                let added = piece("text");
                text.push_str(added.as_str());
                StreamObserver::ri_on_text_delta(observer, index, added.as_str());
            }
            ("thinking_delta", Some(Block::Thinking { text, .. })) => {
                let added = piece("thinking");
                text.push_str(added.as_str());
                StreamObserver::ri_on_thinking_delta(observer, index, added.as_str());
            }
            ("input_json_delta", Some(Block::ToolCall { .. })) => {
                if let Some(arguments) = open.arguments.as_mut() {
                    arguments.push_str(piece("partial_json").as_str());
                }
            }
            ("signature_delta", Some(Block::Thinking { signature, .. })) => {
                signature.push_str(piece("signature").as_str());
            }
            ("signature_delta", Some(Block::RedactedThinking { data })) => {
                data.push_str(piece("signature").as_str());
            }
            _ => {}
        }
        Ok(())
    }

    fn block_stop(&mut self, event: &Json) {
        let key = index_key(event);
        let Some(position) = self
            .open
            .iter()
            .position(|open: &OpenBlock| open.key == key)
        else {
            return;
        };
        let open = self.open.remove(position);
        let Some(text) = open.arguments else {
            return;
        };
        if let Some(Block::ToolCall {
            arguments,
            arguments_error,
            ..
        }) = self.blocks.get_mut(open.content_index)
        {
            let (parsed, error) = parse_tool_arguments(text.as_str());
            *arguments = parsed;
            *arguments_error = error;
        }
    }

    fn message_delta(&mut self, event: &Json) -> Step {
        let delta = event.get("delta");
        let reason = read(delta, "stop_reason")?;
        if let Some(value) = reason
            && is_truthy(value)
        {
            let (stop, message) =
                map_stop_reason(value, delta.and_then(|d: &Json| d.get("stop_details")))?;
            self.stop_reason = Some(stop);
            if message.is_some() {
                self.error_message = message;
            }
        }
        if let Some(usage) = event.get("usage").filter(|u: &&Json| is_truthy(u)) {
            set_count(&mut self.usage.input, usage.get("input_tokens"));
            set_count(&mut self.usage.output, usage.get("output_tokens"));
            set_count(
                &mut self.usage.cache_read,
                usage.get("cache_read_input_tokens"),
            );
            set_count(
                &mut self.usage.cache_write,
                usage.get("cache_creation_input_tokens"),
            );
        }
        Ok(())
    }

    /// The finished message. Pi's end-of-stream checks, in Pi's order.
    pub fn finish(self) -> AssistantMessage {
        let failure = if let Some(message) = self.failure {
            Some(message)
        } else if self.saw_start && !self.saw_stop {
            Some(String::from("Anthropic stream ended before message_stop"))
        } else {
            match self.stop_reason {
                None => Some(String::from("Anthropic stream ended without a stop reason")),
                Some(StopReason::Error) | Some(StopReason::Aborted) => Some(
                    self.error_message
                        .clone()
                        .filter(|m: &String| !m.is_empty())
                        .unwrap_or_else(|| String::from("An unknown error occurred")),
                ),
                Some(_) => None,
            }
        };
        match failure {
            Some(message) => AssistantMessage {
                blocks: self.blocks,
                stop_reason: StopReason::Error,
                error_message: Some(message),
                usage: self.usage,
                retry_after_ms: None,
            },
            None => AssistantMessage {
                blocks: self.blocks,
                stop_reason: self.stop_reason.unwrap_or(StopReason::Error),
                error_message: None,
                usage: self.usage,
                retry_after_ms: None,
            },
        }
    }
}

/// Pi's `mapStopReason`, with Ri's wording for a refusal.
pub fn map_stop_reason(
    reason: &Json,
    details: Option<&Json>,
) -> Result<(StopReason, Option<String>), String> {
    match reason.as_str() {
        Some("end_turn") | Some("pause_turn") | Some("stop_sequence") => {
            Ok((StopReason::Stop, None))
        }
        Some("max_tokens") => Ok((StopReason::Length, None)),
        Some("tool_use") => Ok((StopReason::ToolUse, None)),
        Some("refusal") => Ok((StopReason::Error, Some(refusal_message(details)))),
        Some("sensitive") => Ok((
            StopReason::Error,
            Some(String::from("Provider stopped with: sensitive")),
        )),
        _ => Err(format!("Unhandled stop reason: {}", js_string(reason))),
    }
}

fn refusal_message(details: Option<&Json>) -> String {
    let field = |name: &str| -> Option<&str> {
        details
            .and_then(|d: &Json| d.get(name))
            .and_then(|v: &Json| v.as_str())
            .filter(|s: &&str| !s.is_empty())
    };
    let mut message = String::from("The model declined the request");
    if let Some(category) = field("category") {
        message.push_str(" (category: ");
        message.push_str(category);
        message.push(')');
    }
    if let Some(explanation) = field("explanation") {
        message.push_str(": ");
        message.push_str(explanation);
    }
    message
}

/// Pi's `parseToolCallArguments`: blank text is `{}`; text that does not parse to an object gives `{}`
/// and an `argumentsError` that ends with the text the model sent.
pub fn parse_tool_arguments(text: &str) -> (Json, Option<String>) {
    if trim_js_whitespace(text).is_empty() {
        return (Json::object(), None);
    }
    let reason = match js_parse_with_repair(text) {
        Ok(value @ Json::Object(_)) => return (value, None),
        Ok(_) => String::from("Tool arguments must be a JSON object"),
        Err(message) => message,
    };
    (
        Json::object(),
        Some(format!("{reason}\n\nReceived arguments:\n{text}")),
    )
}

/// `parent.key` as JavaScript reads it: a TypeError when `parent` is undefined or null.
fn read<'a>(parent: Option<&'a Json>, key: &str) -> Result<Option<&'a Json>, String> {
    match parent {
        None => Err(format!(
            "Cannot read properties of undefined (reading '{key}')"
        )),
        Some(Json::Null) => Err(format!("Cannot read properties of null (reading '{key}')")),
        Some(value) => Ok(value.get(key)),
    }
}

/// `value ?? ""` for a field that should be text.
fn nullish_text(value: &Json) -> String {
    match value {
        Json::Null => String::new(),
        other => js_string(other),
    }
}

/// What `text += value` appends in JavaScript.
fn concat_text(value: Option<&Json>) -> String {
    match value {
        None => String::from("undefined"),
        Some(other) => js_string(other),
    }
}

fn index_key(event: &Json) -> String {
    match event.get("index") {
        None => String::from("undefined"),
        Some(value) => ri_json::to_string(value),
    }
}

/// `value || 0` for a token count.
fn count(value: Option<&Json>) -> u64 {
    value.and_then(token_count).unwrap_or(0)
}

/// `if (value != null) field = value` for a token count.
fn set_count(field: &mut u64, value: Option<&Json>) {
    match value {
        None | Some(Json::Null) => {}
        Some(other) => *field = token_count(other).unwrap_or(0),
    }
}

fn token_count(value: &Json) -> Option<u64> {
    let number = value.as_f64()?;
    if number.is_finite() && number > 0.0 {
        Some(number as u64)
    } else {
        Some(0)
    }
}

/// The event's lines as Pi's decoder keeps them for diagnostics, joined with a literal `\n`. Rebuilt
/// from the decoded fields, so comments and unknown fields of the original are not included.
fn raw_lines(event: &SseEvent) -> String {
    let mut lines: Vec<String> = Vec::new();
    if !event.event.is_empty() {
        lines.push(format!("event: {}", event.event));
    }
    for line in event.data.split('\n') {
        lines.push(format!("data: {line}"));
    }
    lines.join("\\n")
}
