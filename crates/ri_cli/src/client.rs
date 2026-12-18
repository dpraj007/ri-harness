//! The pieces the agent loop is given at run time: the model client over HTTP, the local tools, and
//! the sleeper used between retries.

use std::thread;
use std::time::Duration;

use ri_agent::agent_loop::ModelClient;
use ri_agent::agent_loop::Sleeper;
use ri_agent::agent_loop::ToolRunner;
use ri_agent::anthropic::http::Auth;
use ri_agent::anthropic::http::request_headers;
use ri_agent::anthropic::http::request_target;
use ri_agent::anthropic::http::user_agent;
use ri_agent::anthropic::response::ModelResponse;
use ri_agent::anthropic::response::ResponseAssembler;
use ri_agent::types::AssistantMessage;
use ri_agent::types::ToolOutcome;
use ri_json::Json;
use ri_tools::ToolContext;
use ri_wire::url::Url;

use crate::transport::ByteSink;
use crate::transport::Request;
use crate::transport::send;

/// Feeds response bytes to the assembler and says when the response is complete.
struct AssemblerSink {
    assembler: ResponseAssembler,
}

impl ByteSink for AssemblerSink {
    fn ri_cli_push_bytes(&mut self, bytes: &[u8]) -> bool {
        // `push` returns true once the whole response has been seen.
        !self.assembler.push(bytes)
    }
}

/// Sends each request to the Messages API over HTTP.
pub struct HttpModelClient {
    /// The base URL with its path replaced by the request target.
    target: Url,
    /// The request headers, without `host` (each transport adds its own).
    headers: Vec<(String, String)>,
}

impl HttpModelClient {
    pub fn new(base: &Url, auth: Auth, version: &str) -> HttpModelClient {
        let mut target: Url = base.clone();
        target.path = request_target(base);
        let agent: String = user_agent(version);
        let mut headers: Vec<(String, String)> = request_headers(&auth, agent.as_str(), target.host_header().as_str());
        headers.retain(|header: &(String, String)| header.0 != "host");
        HttpModelClient { target, headers }
    }
}

impl ModelClient for HttpModelClient {
    fn ri_send(&mut self, request_body: &str) -> AssistantMessage {
        let request: Request<'_> =
            Request { url: &self.target, method: "POST", headers: self.headers.as_slice(), body: request_body.as_bytes() };
        let mut sink: AssemblerSink = AssemblerSink { assembler: ResponseAssembler::new() };

        if let Err(message) = send(&request, &mut sink) {
            // Worded the way Pi's retry patterns expect a connection failure to read.
            return AssistantMessage::error(format!("Connection error.: {message}").as_str());
        }

        let response: ModelResponse = sink.assembler.finish();
        let retry_after_ms: Option<u64> = response.retry_after_ms();
        let mut message: AssistantMessage = response.message;
        if message.retry_after_ms.is_none() {
            message.retry_after_ms = retry_after_ms;
        }
        message
    }
}

/// Runs tool calls on this machine.
pub struct LocalTools {
    context: ToolContext,
}

impl LocalTools {
    pub fn new(context: ToolContext) -> LocalTools {
        LocalTools { context }
    }
}

impl ToolRunner for LocalTools {
    fn ri_run_tool(&mut self, name: &str, arguments: &Json) -> ToolOutcome {
        let outcome: ri_tools::ToolOutcome = ri_tools::run_tool(&self.context, name, arguments);
        ToolOutcome { text: outcome.text, is_error: outcome.is_error }
    }
}

/// Sleeps the calling thread.
pub struct ThreadSleeper;

impl Sleeper for ThreadSleeper {
    fn ri_sleep_ms(&mut self, ms: u64) {
        thread::sleep(Duration::from_millis(ms));
    }
}
