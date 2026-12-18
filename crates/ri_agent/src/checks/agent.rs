//! The agent loop, auto-retry and print mode, driven by scripted replies.

use std::collections::VecDeque;

use ri_json::Json;

use crate::agent_loop::{
    ModelClient, NoObserver, Observer, RunResult, ToolRunner, not_executed_message, run_agent,
};
use crate::checks::golden::RecordingSleeper;
use crate::checks::replay::faux_config;
use crate::checks::support::{assistant, expect, expect_eq, expect_text};
use crate::print_mode::{TRUNCATED_NOTICE, print_output};
use crate::retry::{
    RetrySettings, all_patterns, delay_for, is_retryable_error_text, retry_delay_ms,
};
use crate::types::{AssistantMessage, Block, Message, StopReason, ToolOutcome, ToolResult};

pub const NAMES: &[&str] = &[
    "agent_length_stop_not_executed",
    "agent_error_stop_runs_no_tools",
    "agent_refusal_runs_no_tools",
    "agent_unknown_tool_and_bad_arguments",
    "agent_edit_repair_reaches_next_request",
    "agent_observer_hooks",
    "retry_schedule_then_give_up",
    "retry_success_resets_and_drops_failure",
    "retry_after_preferred_and_capped",
    "retry_not_for_non_retryable",
    "retry_disabled",
    "retry_classification",
    "retry_patterns_compile",
    "retry_delays",
    "print_mode_outputs",
    "regex_semantics",
];

pub fn run(name: &str) -> Option<Result<(), String>> {
    let result = match name {
        "agent_length_stop_not_executed" => check_length_stop_not_executed(),
        "agent_error_stop_runs_no_tools" => check_error_stop_runs_no_tools(),
        "agent_refusal_runs_no_tools" => check_refusal_runs_no_tools(),
        "agent_unknown_tool_and_bad_arguments" => check_unknown_tool_and_bad_arguments(),
        "agent_edit_repair_reaches_next_request" => check_edit_repair_reaches_next_request(),
        "agent_observer_hooks" => check_observer_hooks(),
        "retry_schedule_then_give_up" => check_retry_schedule_then_give_up(),
        "retry_success_resets_and_drops_failure" => check_retry_success_resets_and_drops_failure(),
        "retry_after_preferred_and_capped" => check_retry_after_preferred_and_capped(),
        "retry_not_for_non_retryable" => check_retry_not_for_non_retryable(),
        "retry_disabled" => check_retry_disabled(),
        "retry_classification" => check_retry_classification(),
        "retry_patterns_compile" => check_retry_patterns_compile(),
        "retry_delays" => check_retry_delays(),
        "print_mode_outputs" => check_print_mode_outputs(),
        "regex_semantics" => check_regex_semantics(),
        _ => return None,
    };
    Some(result)
}

/// Returns scripted replies in order, then a stop with no content; records the bodies.
struct Script {
    replies: VecDeque<AssistantMessage>,
    bodies: Vec<String>,
}

impl ModelClient for Script {
    fn ri_send(&mut self, request_body: &str) -> AssistantMessage {
        self.bodies.push(request_body.to_string());
        self.replies
            .pop_front()
            .unwrap_or_else(|| assistant(vec![Block::Text(String::from("end"))], StopReason::Stop))
    }
}

/// Answers every call with "ran <name>", recording the calls.
#[derive(Default)]
struct Tools {
    calls: Vec<String>,
}

impl ToolRunner for Tools {
    fn ri_run_tool(&mut self, name: &str, arguments: &Json) -> ToolOutcome {
        self.calls
            .push(format!("{name} {}", ri_json::to_string(arguments)));
        ToolOutcome::ok(format!("ran {name}").as_str())
    }
}

struct Outcome {
    result: RunResult,
    bodies: Vec<String>,
    calls: Vec<String>,
    delays: Vec<u64>,
}

fn drive(replies: Vec<AssistantMessage>, retry: RetrySettings) -> Outcome {
    let mut config = faux_config();
    config.retry = retry;
    let mut client = Script {
        replies: replies.into_iter().collect(),
        bodies: Vec::new(),
    };
    let mut tools = Tools::default();
    let mut sleeper = RecordingSleeper::default();
    let result = run_agent(
        &config,
        "go",
        &mut client,
        &mut tools,
        &mut sleeper,
        &mut NoObserver,
    );
    Outcome {
        result,
        bodies: client.bodies,
        calls: tools.calls,
        delays: sleeper.delays,
    }
}

fn call(id: &str, name: &str, arguments: &str) -> Block {
    Block::ToolCall {
        id: id.to_string(),
        name: name.to_string(),
        arguments: ri_json::parse_str(arguments).unwrap_or(Json::Null),
        arguments_error: None,
    }
}

fn failure(text: &str) -> AssistantMessage {
    AssistantMessage::error(text)
}

fn results(messages: &[Message]) -> Vec<(String, bool)> {
    messages
        .iter()
        .filter_map(|m: &Message| match m {
            Message::ToolResult(r) => Some((r.text.clone(), r.is_error)),
            _ => None,
        })
        .collect()
}

fn check_length_stop_not_executed() -> Result<(), String> {
    let cut = assistant(
        vec![
            Block::Text(String::from("Writing")),
            call("t1", "write", r#"{"path":"a","content":"x"}"#),
            call("t2", "nope", "{}"),
        ],
        StopReason::Length,
    );
    let run = drive(vec![cut], RetrySettings::default());
    expect_eq("tools run", &Vec::<String>::new(), &run.calls)?;
    expect_eq("requests", &2usize, &run.bodies.len())?;
    let expected = vec![
        (not_executed_message("write"), true),
        (not_executed_message("nope"), true),
    ];
    expect_eq(
        "results",
        &expected,
        &results(run.result.messages.as_slice()),
    )?;
    expect_text(
        "text",
        "Tool call \"write\" was not executed: the response hit the output token limit, so its arguments may be truncated. Re-issue the tool call with complete arguments.",
        not_executed_message("write").as_str(),
    )?;
    // A final Length stop without tool calls ends the run, and print mode reports it.
    let final_cut = drive(
        vec![assistant(
            vec![Block::Text(String::from("Partial"))],
            StopReason::Length,
        )],
        RetrySettings::default(),
    );
    expect_eq("one request", &1usize, &final_cut.bodies.len())?;
    let output = print_output(final_cut.result.messages.as_slice());
    expect_eq("stdout", &String::from("Partial\n"), &output.stdout)?;
    expect_eq("stderr", &format!("{TRUNCATED_NOTICE}\n"), &output.stderr)?;
    expect_eq("exit", &1, &output.exit_code)
}

fn check_error_stop_runs_no_tools() -> Result<(), String> {
    let mut failed = assistant(
        vec![call("t1", "bash", r#"{"command":"ls"}"#)],
        StopReason::Error,
    );
    failed.error_message = Some(String::from("400 invalid"));
    let run = drive(vec![failed], RetrySettings::default());
    expect_eq("tools run", &Vec::<String>::new(), &run.calls)?;
    expect_eq("requests", &1usize, &run.bodies.len())?;
    expect_eq("messages", &2usize, &run.result.messages.len())?;
    let aborted = drive(
        vec![AssistantMessage::aborted("")],
        RetrySettings::default(),
    );
    let output = print_output(aborted.result.messages.as_slice());
    expect_eq(
        "aborted stderr",
        &String::from("Request aborted\n"),
        &output.stderr,
    )?;
    expect_eq("aborted exit", &1, &output.exit_code)
}

fn check_refusal_runs_no_tools() -> Result<(), String> {
    let mut refused = assistant(
        vec![call("t1", "bash", r#"{"command":"rm -rf /"}"#)],
        StopReason::Error,
    );
    refused.error_message = Some(String::from(
        "The model declined the request (category: cyber): Not allowed.",
    ));
    let run = drive(vec![refused], RetrySettings::default());
    expect_eq("tools run", &Vec::<String>::new(), &run.calls)?;
    expect_eq("not retried", &1usize, &run.bodies.len())?;
    let output = print_output(run.result.messages.as_slice());
    expect_eq(
        "stderr",
        &String::from("The model declined the request (category: cyber): Not allowed.\n"),
        &output.stderr,
    )?;
    expect_eq("stdout", &String::new(), &output.stdout)?;
    expect_eq("exit", &1, &output.exit_code)
}

fn check_unknown_tool_and_bad_arguments() -> Result<(), String> {
    let bad = Block::ToolCall {
        id: String::from("t2"),
        name: String::from("read"),
        arguments: Json::object(),
        arguments_error: Some(String::from(
            "Tool arguments must be a JSON object\n\nReceived arguments:\n[]",
        )),
    };
    let turn = assistant(
        vec![
            call("t1", "grep", "{}"),
            bad,
            call("t3", "read", "{}"),
            call("t4", "read", r#"{"path":"ok","limit":"3"}"#),
        ],
        StopReason::ToolUse,
    );
    let run = drive(vec![turn], RetrySettings::default());
    expect_eq(
        "only the valid call ran, coerced",
        &vec![String::from(r#"read {"path":"ok","limit":3}"#)],
        &run.calls,
    )?;
    let expected = vec![
        (String::from("Tool grep not found"), true),
        (
            String::from(
                "Invalid arguments for tool \"read\": Tool arguments must be a JSON object\n\nReceived arguments:\n[]",
            ),
            true,
        ),
        (
            String::from(
                "Validation failed for tool \"read\":\n  - path: missing\n\nReceived arguments:\n{}",
            ),
            true,
        ),
        (String::from("ran read"), false),
    ];
    expect_eq(
        "results",
        &expected,
        &results(run.result.messages.as_slice()),
    )?;
    // The transcript keeps the model's arguments, not the coerced ones.
    let second = run.bodies.get(1).ok_or("no second request")?;
    expect(
        "arguments as sent",
        second.contains(r#""input":{"path":"ok","limit":"3"}"#),
    )
}

fn check_edit_repair_reaches_next_request() -> Result<(), String> {
    let turn = assistant(
        vec![call(
            "t1",
            "edit",
            r#"{"path":"f","edits":"[{\"oldText\":\"a\",\"newText\":\"b\"}]"}"#,
        )],
        StopReason::ToolUse,
    );
    let run = drive(vec![turn], RetrySettings::default());
    expect_eq(
        "ran",
        &vec![String::from(
            r#"edit {"path":"f","edits":[{"oldText":"a","newText":"b"}]}"#,
        )],
        &run.calls,
    )?;
    let second = run.bodies.get(1).ok_or("no second request")?;
    expect(
        "repaired in replay",
        second.contains(r#""input":{"path":"f","edits":[{"oldText":"a","newText":"b"}]}"#),
    )
}

#[derive(Default)]
struct Log {
    events: Vec<String>,
}

impl Observer for Log {
    fn ri_on_turn_start(&mut self, turn: usize) {
        self.events.push(format!("turn {turn}"));
    }
    fn ri_on_assistant_message(&mut self, message: &AssistantMessage) {
        self.events
            .push(format!("reply {}", message.stop_reason.pi_name()));
    }
    fn ri_on_tool_start(&mut self, id: &str, name: &str, _arguments: &Json) {
        self.events.push(format!("start {id} {name}"));
    }
    fn ri_on_tool_end(&mut self, result: &ToolResult) {
        self.events
            .push(format!("end {} {}", result.tool_call_id, result.is_error));
    }
    fn ri_on_retry(&mut self, attempt: u32, max_attempts: u32, delay_ms: u64, error: &str) {
        self.events
            .push(format!("retry {attempt}/{max_attempts} {delay_ms} {error}"));
    }
}

fn check_observer_hooks() -> Result<(), String> {
    let config = faux_config();
    let mut client = Script {
        replies: vec![
            failure("Connection error."),
            assistant(
                vec![
                    call("t1", "bash", r#"{"command":"ls"}"#),
                    call("t2", "nope", "{}"),
                ],
                StopReason::ToolUse,
            ),
        ]
        .into_iter()
        .collect(),
        bodies: Vec::new(),
    };
    let mut tools = Tools::default();
    let mut sleeper = RecordingSleeper::default();
    let mut log = Log::default();
    run_agent(
        &config,
        "go",
        &mut client,
        &mut tools,
        &mut sleeper,
        &mut log,
    );
    let expected: Vec<String> = [
        "turn 1",
        "reply error",
        "retry 1/3 2000 Connection error.",
        "turn 2",
        "reply toolUse",
        "start t1 bash",
        "end t1 false",
        "start t2 nope",
        "end t2 true",
        "turn 3",
        "reply stop",
    ]
    .iter()
    .map(|s: &&str| s.to_string())
    .collect();
    expect_eq("events", &expected, &log.events)
}

fn check_retry_schedule_then_give_up() -> Result<(), String> {
    let overloaded =
        r#"529 {"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#;
    let replies: Vec<AssistantMessage> = (0..5).map(|_| failure(overloaded)).collect();
    let run = drive(replies, RetrySettings::default());
    expect_eq("delays", &vec![2000u64, 4000, 8000], &run.delays)?;
    expect_eq("requests", &4usize, &run.bodies.len())?;
    expect_eq("retries", &3u32, &run.result.retries)?;
    let first = run.bodies.first().ok_or("no request")?;
    for body in &run.bodies {
        expect_text(
            "failed attempts are not re-sent",
            first.as_str(),
            body.as_str(),
        )?;
    }
    expect_eq("transcript", &2usize, &run.result.messages.len())?;
    let output = print_output(run.result.messages.as_slice());
    expect_eq("stderr", &format!("{overloaded}\n"), &output.stderr)?;
    expect_eq("exit", &1, &output.exit_code)
}

fn check_retry_success_resets_and_drops_failure() -> Result<(), String> {
    let replies = vec![
        failure("Anthropic stream ended before message_stop"),
        assistant(
            vec![call("t1", "bash", r#"{"command":"ls"}"#)],
            StopReason::ToolUse,
        ),
        failure("500 Internal server error"),
        failure("500 Internal server error"),
        assistant(vec![Block::Text(String::from("ok"))], StopReason::Stop),
    ];
    let run = drive(replies, RetrySettings::default());
    // The counter starts again after a successful turn.
    expect_eq("delays", &vec![2000u64, 2000, 4000], &run.delays)?;
    expect_eq("requests", &5usize, &run.bodies.len())?;
    let errors = run
        .result
        .messages
        .iter()
        .filter(
            |m: &&Message| matches!(m, Message::Assistant(a) if a.stop_reason == StopReason::Error),
        )
        .count();
    expect_eq("no failed attempts kept", &0usize, &errors)?;
    expect_eq(
        "stdout",
        &String::from("ok\n"),
        &print_output(run.result.messages.as_slice()).stdout,
    )
}

fn check_retry_after_preferred_and_capped() -> Result<(), String> {
    let mut hinted = failure("429 rate_limit_error");
    hinted.retry_after_ms = Some(5000);
    let mut long = failure("429 rate_limit_error");
    long.retry_after_ms = Some(3_600_000);
    let run = drive(
        vec![hinted, long, failure("429 rate_limit_error")],
        RetrySettings::default(),
    );
    expect_eq("delays", &vec![5000u64, 60000, 8000], &run.delays)?;
    let settings = RetrySettings::default();
    expect_eq("hint wins", &1000u64, &delay_for(&settings, 3, Some(1000)))?;
    expect_eq("computed", &8000u64, &delay_for(&settings, 3, None))
}

fn check_retry_not_for_non_retryable() -> Result<(), String> {
    let texts = [
        r#"400 {"type":"error","error":{"type":"invalid_request_error","message":"bad"},"request_id":"req_1"}"#,
        r#"429 {"type":"error","error":{"type":"rate_limit_error","message":"enforced_spend_limit_reached: spend cap"}}"#,
        "401 invalid x-api-key",
        "The model declined the request",
    ];
    for text in texts {
        let run = drive(vec![failure(text)], RetrySettings::default());
        expect_eq(text, &1usize, &run.bodies.len())?;
        expect_eq(text, &Vec::<u64>::new(), &run.delays)?;
    }
    Ok(())
}

fn check_retry_disabled() -> Result<(), String> {
    let settings = RetrySettings {
        enabled: false,
        ..RetrySettings::default()
    };
    let run = drive(vec![failure("503 overloaded")], settings);
    expect_eq("requests", &1usize, &run.bodies.len())
}

fn check_retry_classification() -> Result<(), String> {
    let retryable = [
        r#"529 {"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#,
        r#"429 {"type":"error","error":{"type":"rate_limit_error","message":"Number of request tokens has exceeded your per-minute rate limit"}}"#,
        "429 status code (no body)",
        r#"500 {"type":"error","error":{"type":"api_error","message":"Internal server error"}}"#,
        "502 Bad Gateway",
        "HTTP 503",
        "Connection error.: the connection closed before a response arrived",
        "connection closed before the response body was complete: expected 10 more bytes",
        "Anthropic stream ended before message_stop",
        "Anthropic stream ended without a stop reason",
        "read ECONNRESET",
        "Request timed out.",
        "fetch failed",
        "socket hang up",
        "Service Unavailable",
        "Throttling error: slow down",
    ];
    for text in retryable {
        expect(
            format!("retryable: {text}").as_str(),
            is_retryable_error_text(text),
        )?;
    }
    let not_retryable = [
        r#"400 {"type":"error","error":{"type":"invalid_request_error","message":"faux: scripted bad request"},"request_id":"req_faux_0001"}"#,
        r#"{"type":"error","error":{"type":"invalid_request_error","message":"faux: scripted stream failure"}}"#,
        r#"429 {"type":"error","error":{"type":"rate_limit_error","message":"enforced_spend_limit_reached"}}"#,
        "429 insufficient_quota",
        "503 billing problem",
        r#"{"code": 1308, "message": "limit"} 429"#,
        "You have reached your monthly usage limit",
        "error code 5290",
        "id a500b",
        "Xthrottling error: slow down",
        "Provider stopped with: sensitive",
        "",
    ];
    for text in not_retryable {
        expect(
            format!("not retryable: {text}").as_str(),
            !is_retryable_error_text(text),
        )?;
    }
    Ok(())
}

fn check_retry_patterns_compile() -> Result<(), String> {
    for pattern in all_patterns() {
        if let Err(error) = crate::regex::Regex::new(pattern) {
            return Err(format!("{pattern}: {error}"));
        }
    }
    Ok(())
}

fn check_retry_delays() -> Result<(), String> {
    let settings = RetrySettings::default();
    let delays: Vec<u64> = [1u32, 2, 3, 4, 5, 6, 64, u32::MAX]
        .iter()
        .map(|a: &u32| retry_delay_ms(&settings, *a))
        .collect();
    expect_eq(
        "delays",
        &vec![2000u64, 4000, 8000, 16000, 32000, 60000, 60000, 60000],
        &delays,
    )?;
    expect_eq("attempt 0 as 1", &2000u64, &retry_delay_ms(&settings, 0))?;
    expect_eq(
        "defaults",
        &(true, 3u32, 2000u64, 60000u64),
        &(
            settings.enabled,
            settings.max_retries,
            settings.base_delay_ms,
            settings.max_delay_ms,
        ),
    )
}

fn check_print_mode_outputs() -> Result<(), String> {
    let two_texts = vec![
        Message::User(String::from("q")),
        Message::Assistant(assistant(
            vec![
                Block::Thinking {
                    text: String::from("t"),
                    signature: String::from("s"),
                },
                Block::Text(String::from("one")),
                call("x", "read", "{}"),
                Block::Text(String::new()),
                Block::Text(String::from("two")),
            ],
            StopReason::Stop,
        )),
    ];
    let output = print_output(two_texts.as_slice());
    expect_eq("stdout", &String::from("one\n\ntwo\n"), &output.stdout)?;
    expect_eq("stderr", &String::new(), &output.stderr)?;
    expect_eq("exit", &0, &output.exit_code)?;
    let only_user = print_output(&[Message::User(String::from("q"))]);
    expect_eq(
        "only user",
        &(String::new(), String::new(), 0),
        &(only_user.stdout, only_user.stderr, only_user.exit_code),
    )?;
    let mut error = failure("");
    error.error_message = None;
    let error_output = print_output(&[Message::Assistant(error)]);
    expect_eq(
        "error without text",
        &String::from("Request error\n"),
        &error_output.stderr,
    )?;
    let empty = print_output(&[]);
    expect_eq("empty", &0, &empty.exit_code)
}

fn check_regex_semantics() -> Result<(), String> {
    use crate::regex::Regex;
    let cases: Vec<(&str, &str, bool)> = vec![
        ("rate.?limit", "RATE LIMIT", true),
        ("rate.?limit", "ratelimit", true),
        ("rate.?limit", "rate\nlimit", false),
        ("^throttling error:", "Throttling Error: x", true),
        ("^throttling error:", "x throttling error:", false),
        ("timed? out", "time out", true),
        ("timed? out", "timedout", false),
        ("(?<![a-z0-9])(?:429|529)(?![a-z0-9])", "status 529.", true),
        ("(?<![a-z0-9])(?:429|529)(?![a-z0-9])", "x529", false),
        ("(?<![a-z0-9])(?:429|529)(?![a-z0-9])", "4290", false),
        (
            r#""code"\s*:\s*"?1308(?![0-9])"#,
            r#"{"code" : "1308"}"#,
            true,
        ),
        (
            r#""code"\s*:\s*"?1308(?![0-9])"#,
            r#"{"code":13089}"#,
            false,
        ),
        (
            r"request to \S+ failed, reason:",
            "request to https://x/y failed, reason: boom",
            true,
        ),
        (
            "reached (?:your monthly|today's) .*?(?:allowance|limit)",
            "You reached today's usage limit",
            true,
        ),
        ("a+b*c", "xaaac", true),
        ("[^a-c]x", "bx", false),
        ("end$", "the end", true),
        ("end$", "ending", false),
    ];
    for (pattern, text, expected) in cases {
        let regex = Regex::new(pattern)?;
        expect_eq(
            format!("{pattern} on {text:?}").as_str(),
            &expected,
            &regex.is_match(text),
        )?;
    }
    for bad in ["(", "[a", "a{2}", "*a", "\\"] {
        expect(format!("rejects {bad}").as_str(), Regex::new(bad).is_err())?;
    }
    Ok(())
}
