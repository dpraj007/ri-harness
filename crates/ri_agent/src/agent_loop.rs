//! The agent loop: Pi's `runAgentLoop` (`packages/agent/src/agent-loop.ts`) with the auto-retry of
//! its session (`packages/coding-agent/src/core/agent-session.ts`), reduced to what reaches the
//! transcript.
//!
//! Each turn sends the whole transcript; the reply is appended; its tool calls run one after another
//! in call order and their results are appended; the loop ends after a turn without tool calls, or
//! at an `Error` or `Aborted` stop (whose tool calls are not run). A `Length` stop does not run its
//! tool calls either: each gets Pi's "was not executed" error result and the loop goes on. There is
//! no turn limit. Unknown tools and bad arguments become error results without calling the runner.
//!
//! Retries: a turn that failed with a retryable error is retried after a delay (2000 ms doubling, at
//! most 60 s, or the provider's `retry-after`), at most 3 times in a row; the failed attempt is left
//! out of the transcript, as Pi omits it from what it re-sends. The final failure, when retries run
//! out or the error is not retryable, stays and ends the run.
//!
//! Simplified from Pi without changing the transcript: no steering or follow-up queues, tools never
//! run in parallel, no compaction.

use ri_json::Json;

use crate::anthropic::config::RequestConfig;
use crate::anthropic::request::build_request_body;
use crate::retry::{RetrySettings, delay_for, is_retryable};
use crate::tool_specs::ToolSpec;
use crate::types::{AssistantMessage, Block, Message, StopReason, ToolOutcome, ToolResult};
use crate::validation::prepare_tool_call;

/// Sends one request body and returns the model's reply. Transport failures come back as an
/// `Error` stop with the failure in `error_message`.
pub trait ModelClient {
    fn ri_send(&mut self, request_body: &str) -> AssistantMessage;
}

/// Runs one tool with validated arguments.
pub trait ToolRunner {
    fn ri_run_tool(&mut self, name: &str, arguments: &Json) -> ToolOutcome;
}

/// Waits between retries.
pub trait Sleeper {
    fn ri_sleep_ms(&mut self, ms: u64);
}

/// Hears about the run as it happens. Every hook defaults to doing nothing.
pub trait Observer {
    /// A request is about to be sent; `turn` counts requests from 1.
    fn ri_on_turn_start(&mut self, _turn: usize) {}
    /// A reply arrived (also a failed one that is about to be retried).
    fn ri_on_assistant_message(&mut self, _message: &AssistantMessage) {}
    /// A tool call is about to run (or to be answered with an error).
    fn ri_on_tool_start(&mut self, _id: &str, _name: &str, _arguments: &Json) {}
    /// A tool call has its result.
    fn ri_on_tool_end(&mut self, _result: &ToolResult) {}
    /// A failed turn will be retried after `delay_ms`; `attempt` counts from 1.
    fn ri_on_retry(&mut self, _attempt: u32, _max_attempts: u32, _delay_ms: u64, _error: &str) {}
}

/// An `Observer` that ignores everything.
pub struct NoObserver;

impl Observer for NoObserver {}

/// What a run is made of besides the prompt.
#[derive(Debug, Clone, PartialEq)]
pub struct AgentConfig {
    pub request: RequestConfig,
    /// The tools the model is offered and the loop accepts calls for, in request order.
    pub tools: Vec<ToolSpec>,
    pub retry: RetrySettings,
}

/// The finished run.
#[derive(Debug, Clone, PartialEq)]
pub struct RunResult {
    /// The transcript: the prompt, replies and tool results (retried attempts left out).
    pub messages: Vec<Message>,
    /// Requests sent, retries included.
    pub request_count: usize,
    /// Retries made.
    pub retries: u32,
}

/// Pi's result for a tool call of a reply cut off by the output limit.
pub fn not_executed_message(name: &str) -> String {
    format!(
        "Tool call \"{name}\" was not executed: the response hit the output token limit, so its arguments may be truncated. Re-issue the tool call with complete arguments."
    )
}

/// Runs the agent on `prompt` until it stops.
pub fn run_agent(
    config: &AgentConfig,
    prompt: &str,
    client: &mut dyn ModelClient,
    tools: &mut dyn ToolRunner,
    sleeper: &mut dyn Sleeper,
    observer: &mut dyn Observer,
) -> RunResult {
    let mut result = RunResult {
        messages: vec![Message::User(prompt.to_string())],
        request_count: 0,
        retries: 0,
    };
    let mut attempt: u32 = 0;
    loop {
        result.request_count += 1;
        Observer::ri_on_turn_start(observer, result.request_count);
        let body = build_request_body(
            &config.request,
            config.tools.as_slice(),
            result.messages.as_slice(),
        );
        let mut reply = ModelClient::ri_send(client, body.as_str());
        Observer::ri_on_assistant_message(observer, &reply);
        if reply.stop_reason != StopReason::Error {
            attempt = 0;
        } else if config.retry.enabled && is_retryable(&reply) && attempt < config.retry.max_retries
        {
            attempt += 1;
            result.retries += 1;
            let delay = delay_for(&config.retry, attempt, reply.retry_after_ms);
            let error = reply.error_message.as_deref().unwrap_or("Unknown error");
            Observer::ri_on_retry(observer, attempt, config.retry.max_retries, delay, error);
            Sleeper::ri_sleep_ms(sleeper, delay);
            continue;
        }
        let stop = reply.stop_reason;
        if matches!(stop, StopReason::Error | StopReason::Aborted) {
            result.messages.push(Message::Assistant(reply));
            return result;
        }
        let calls = prepare_calls(config.tools.as_slice(), &mut reply, stop);
        result.messages.push(Message::Assistant(reply));
        if calls.is_empty() {
            return result;
        }
        for call in calls {
            let outcome = execute(call, tools, observer);
            result.messages.push(Message::ToolResult(outcome));
        }
    }
}

/// One tool call, ready to run or already answered.
struct PreparedCall {
    id: String,
    name: String,
    arguments: Json,
    run: Result<Json, String>,
}

/// Prepares every tool call of `reply` in order. Preparation can rewrite a call's arguments in the
/// reply, as Pi's edit tool does, so this runs before the reply joins the transcript.
fn prepare_calls(
    specs: &[ToolSpec],
    reply: &mut AssistantMessage,
    stop: StopReason,
) -> Vec<PreparedCall> {
    let mut calls: Vec<PreparedCall> = Vec::new();
    for block in reply.blocks.iter_mut() {
        let Block::ToolCall {
            id,
            name,
            arguments,
            arguments_error,
        } = block
        else {
            continue;
        };
        let run = if stop == StopReason::Length {
            Err(not_executed_message(name.as_str()))
        } else {
            prepare_tool_call(specs, name.as_str(), arguments, arguments_error.as_deref())
        };
        calls.push(PreparedCall {
            id: id.clone(),
            name: name.clone(),
            arguments: arguments.clone(),
            run,
        });
    }
    calls
}

fn execute(
    call: PreparedCall,
    tools: &mut dyn ToolRunner,
    observer: &mut dyn Observer,
) -> ToolResult {
    Observer::ri_on_tool_start(
        observer,
        call.id.as_str(),
        call.name.as_str(),
        &call.arguments,
    );
    let outcome = match call.run {
        Ok(arguments) => ToolRunner::ri_run_tool(tools, call.name.as_str(), &arguments),
        Err(message) => ToolOutcome::error(message.as_str()),
    };
    let result = ToolResult {
        tool_call_id: call.id,
        tool_name: call.name,
        text: outcome.text,
        is_error: outcome.is_error,
    };
    Observer::ri_on_tool_end(observer, &result);
    result
}
