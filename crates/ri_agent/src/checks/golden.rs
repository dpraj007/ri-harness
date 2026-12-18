//! The recorded scenarios as Rust values, and the fakes that replay them through the agent loop.

use std::collections::VecDeque;

use ri_json::Json;

use crate::agent_loop::{ModelClient, Sleeper, ToolRunner};
use crate::checks::support::{assemble_irregular, chunked_http, head_bytes};
use crate::system_prompt::{ModelInfo, PromptInput, build_system_prompt};
use crate::tool_specs::builtin_tools;
use crate::types::{AssistantMessage, ToolOutcome};

/// One scripted response as `tests/faux/server.py` sends it.
pub struct GoldenResponse {
    /// Status line and headers, separated by LF (CRLF on the wire).
    pub head: &'static str,
    /// Whether the body is sent chunked, one chunk per SSE frame.
    pub chunked: bool,
    /// The body; for SSE the LF-only event frames.
    pub body: &'static str,
}

impl GoldenResponse {
    /// The response bytes exactly as the faux server writes them.
    pub fn bytes(&self) -> Vec<u8> {
        if self.chunked {
            return chunked_http(self.head, self.body);
        }
        let mut out = head_bytes(self.head);
        out.extend_from_slice(self.body.as_bytes());
        out
    }
}

/// One tool result Pi sent back.
pub struct GoldenToolResult {
    pub id: &'static str,
    pub name: &'static str,
    pub text: &'static str,
    pub is_error: bool,
    /// False when Pi answered the call without running the tool.
    pub executed: bool,
}

/// One recorded run of Pi against a scenario.
pub struct GoldenScenario {
    pub name: &'static str,
    pub prompt: &'static str,
    pub responses: Vec<GoldenResponse>,
    pub tool_results: Vec<GoldenToolResult>,
    /// Per request, the messages it adds to the previous request (a JSON array).
    pub added_messages: Vec<&'static str>,
    pub stdout: &'static str,
    pub stderr: &'static str,
    pub exit_code: i32,
}

/// The faux server's answer once the script is used up.
pub fn exhausted_response(seq: usize) -> Vec<u8> {
    let body = format!(
        "{{\"type\": \"error\", \"error\": {{\"type\": \"api_error\", \"message\": \"faux server: script exhausted, request {seq} has no scripted response\"}}, \"request_id\": \"req_faux_{:04}\"}}",
        seq
    );
    let head = format!(
        "HTTP/1.1 500 Internal Server Error\ncontent-type: application/json\ncontent-length: {}",
        body.len()
    );
    let mut out = head_bytes(head.as_str());
    out.extend_from_slice(body.as_bytes());
    out
}

/// The model the recordings were made with.
pub fn faux_model() -> ModelInfo {
    ModelInfo {
        id: String::from("claude-faux-1"),
        name: String::from("Claude Faux 1"),
        provider: String::from("anthropic"),
    }
}

/// The working directory as the recordings show it: the recorder replaced the real path with this
/// placeholder in requests and outputs, so Ri's prompt is built with the same text.
pub const WORKDIR: &str = "<WORKDIR>";

/// Ri's system prompt for the recorded runs.
pub fn ri_prompt() -> String {
    let tools = builtin_tools();
    let model = faux_model();
    build_system_prompt(&PromptInput {
        tools: tools.as_slice(),
        custom_prompt: None,
        append_prompt: None,
        context_files: &[],
        model: Some(&model),
        cwd: WORKDIR,
    })
}

/// Replays the recorded responses, each fed through the assembler in irregular chunks.
pub struct RecordedClient {
    responses: Vec<Vec<u8>>,
    pub bodies: Vec<String>,
}

impl RecordedClient {
    pub fn new(scenario: &GoldenScenario) -> RecordedClient {
        RecordedClient {
            responses: scenario
                .responses
                .iter()
                .map(|r: &GoldenResponse| r.bytes())
                .collect(),
            bodies: Vec::new(),
        }
    }
}

impl ModelClient for RecordedClient {
    fn ri_send(&mut self, request_body: &str) -> AssistantMessage {
        self.bodies.push(request_body.to_string());
        let seq = self.bodies.len();
        let bytes = match self.responses.get(seq - 1) {
            Some(bytes) => bytes.clone(),
            None => exhausted_response(seq),
        };
        assemble_irregular(bytes.as_slice(), seq).message
    }
}

/// Returns the results Pi's tools produced, in order, checking the tool names.
pub struct RecordedTools {
    queue: VecDeque<(String, ToolOutcome)>,
    pub problems: Vec<String>,
}

impl RecordedTools {
    pub fn new(scenario: &GoldenScenario) -> RecordedTools {
        let mut queue: VecDeque<(String, ToolOutcome)> = VecDeque::new();
        for result in &scenario.tool_results {
            if result.executed {
                let outcome = ToolOutcome {
                    text: result.text.to_string(),
                    is_error: result.is_error,
                };
                queue.push_back((result.name.to_string(), outcome));
            }
        }
        RecordedTools {
            queue,
            problems: Vec::new(),
        }
    }

    pub fn remaining(&self) -> usize {
        self.queue.len()
    }
}

impl ToolRunner for RecordedTools {
    fn ri_run_tool(&mut self, name: &str, _arguments: &Json) -> ToolOutcome {
        match self.queue.pop_front() {
            Some((expected, outcome)) => {
                if expected != name {
                    self.problems
                        .push(format!("ran tool {name}, the recording ran {expected}"));
                }
                outcome
            }
            None => {
                self.problems
                    .push(format!("ran tool {name} more often than the recording"));
                ToolOutcome::error("no recorded result")
            }
        }
    }
}

/// Records requested sleeps instead of sleeping.
#[derive(Default)]
pub struct RecordingSleeper {
    pub delays: Vec<u64>,
}

impl Sleeper for RecordingSleeper {
    fn ri_sleep_ms(&mut self, ms: u64) {
        self.delays.push(ms);
    }
}

/// The recorded request bodies, rebuilt from the template and the added messages, each re-serialised
/// with `ri_json::to_string` after setting the system text to `system_text`.
pub fn expected_bodies(
    template: &str,
    scenario: &GoldenScenario,
    system_text: &str,
) -> Result<Vec<String>, String> {
    let base =
        ri_json::parse_str(template).map_err(|e: ri_json::JsonError| format!("template: {e}"))?;
    let mut messages: Vec<Json> = Vec::new();
    let mut out: Vec<String> = Vec::new();
    for (index, added) in scenario.added_messages.iter().enumerate() {
        if let Some(last) = messages.last_mut() {
            strip_last_cache_control(last);
        }
        let parsed = ri_json::parse_str(added)
            .map_err(|e: ri_json::JsonError| format!("request {}: {e}", index + 1))?;
        match parsed {
            Json::Array(items) => messages.extend(items),
            _ => {
                return Err(format!(
                    "request {}: added messages are not an array",
                    index + 1
                ));
            }
        }
        let mut body = base.clone();
        body.set("messages", Json::Array(messages.clone()));
        set_system_text(&mut body, system_text);
        out.push(ri_json::to_string(&body));
    }
    Ok(out)
}

/// The system text of the first recorded request.
pub fn recorded_system_text(template: &str) -> Option<String> {
    let base = ri_json::parse_str(template).ok()?;
    let text = base.get("system")?.at(0)?.get("text")?.as_str()?;
    Some(text.to_string())
}

fn strip_last_cache_control(message: &mut Json) {
    let Json::Object(members) = message else {
        return;
    };
    for (key, value) in members.iter_mut() {
        if key == "content"
            && let Json::Array(blocks) = value
            && let Some(Json::Object(fields)) = blocks.last_mut()
        {
            fields.retain(|field: &(String, Json)| field.0 != "cache_control");
        }
    }
}

fn set_system_text(body: &mut Json, text: &str) {
    let Json::Object(members) = body else {
        return;
    };
    for (key, value) in members.iter_mut() {
        if key == "system"
            && let Json::Array(blocks) = value
            && let Some(first) = blocks.first_mut()
        {
            first.set("text", Json::string(text));
        }
    }
}
