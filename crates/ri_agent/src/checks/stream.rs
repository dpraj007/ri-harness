//! Stream parsing: stop reasons, tool-call arguments, thinking blocks, errors and early ends.

use ri_json::Json;
use ri_wire::sse::SseEvent;

use crate::anthropic::stream::{StreamObserver, StreamState, parse_tool_arguments};
use crate::checks::support::{MESSAGE_START, expect, expect_eq, expect_text};
use crate::types::{AssistantMessage, Block, StopReason, Usage};

pub const NAMES: &[&str] = &[
    "stream_stop_reason_mapping",
    "stream_refusal_message",
    "stream_tool_arguments_valid",
    "stream_tool_argument_errors",
    "stream_thinking_and_redacted",
    "stream_error_event",
    "stream_ended_early",
    "stream_bad_event_data",
    "stream_ping_and_unknown_events_ignored",
    "stream_usage",
    "stream_text_observer",
];

pub fn run(name: &str) -> Option<Result<(), String>> {
    let result = match name {
        "stream_stop_reason_mapping" => check_stop_reason_mapping(),
        "stream_refusal_message" => check_refusal_message(),
        "stream_tool_arguments_valid" => check_tool_arguments_valid(),
        "stream_tool_argument_errors" => check_tool_argument_errors(),
        "stream_thinking_and_redacted" => check_thinking_and_redacted(),
        "stream_error_event" => check_error_event(),
        "stream_ended_early" => check_ended_early(),
        "stream_bad_event_data" => check_bad_event_data(),
        "stream_ping_and_unknown_events_ignored" => check_ping_and_unknown_events_ignored(),
        "stream_usage" => check_usage(),
        "stream_text_observer" => check_text_observer(),
        _ => return None,
    };
    Some(result)
}

fn event(name: &str, data: &str) -> SseEvent {
    SseEvent {
        event: name.to_string(),
        data: data.to_string(),
    }
}

struct Collect {
    text: String,
    thinking: String,
}

impl StreamObserver for Collect {
    fn ri_on_text_delta(&mut self, _content_index: usize, delta: &str) {
        self.text.push_str(delta);
    }
    fn ri_on_thinking_delta(&mut self, _content_index: usize, delta: &str) {
        self.thinking.push_str(delta);
    }
}

fn parse_events(events: &[(&str, &str)]) -> AssistantMessage {
    let mut state = StreamState::new();
    let mut observer = Collect {
        text: String::new(),
        thinking: String::new(),
    };
    for (name, data) in events {
        state.handle(&event(name, data), &mut observer);
    }
    state.finish()
}

/// A text block "hi", then a message_delta whose `delta` is `delta`, then message_stop.
fn with_delta(delta: &str) -> AssistantMessage {
    let message_delta =
        format!(r#"{{"type":"message_delta","delta":{delta},"usage":{{"output_tokens":3}}}}"#);
    parse_events(&[
        ("message_start", MESSAGE_START),
        (
            "content_block_start",
            r#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#,
        ),
        (
            "content_block_delta",
            r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"hi"}}"#,
        ),
        (
            "content_block_stop",
            r#"{"type":"content_block_stop","index":0}"#,
        ),
        ("message_delta", message_delta.as_str()),
        ("message_stop", r#"{"type":"message_stop"}"#),
    ])
}

fn check_stop_reason_mapping() -> Result<(), String> {
    let cases: Vec<(&str, StopReason, Option<&str>)> = vec![
        (r#"{"stop_reason":"end_turn"}"#, StopReason::Stop, None),
        (r#"{"stop_reason":"pause_turn"}"#, StopReason::Stop, None),
        (
            r#"{"stop_reason":"stop_sequence","stop_sequence":"X"}"#,
            StopReason::Stop,
            None,
        ),
        (r#"{"stop_reason":"max_tokens"}"#, StopReason::Length, None),
        (r#"{"stop_reason":"tool_use"}"#, StopReason::ToolUse, None),
        (
            r#"{"stop_reason":"refusal"}"#,
            StopReason::Error,
            Some("The model declined the request"),
        ),
        (
            r#"{"stop_reason":"sensitive"}"#,
            StopReason::Error,
            Some("Provider stopped with: sensitive"),
        ),
        (
            r#"{"stop_reason":"model_context_window_exceeded"}"#,
            StopReason::Error,
            Some("Unhandled stop reason: model_context_window_exceeded"),
        ),
        (
            r#"{"stop_reason":null}"#,
            StopReason::Error,
            Some("Anthropic stream ended without a stop reason"),
        ),
        (
            r#"{}"#,
            StopReason::Error,
            Some("Anthropic stream ended without a stop reason"),
        ),
    ];
    for (delta, stop, message) in cases {
        let parsed = with_delta(delta);
        expect_eq(delta, &stop, &parsed.stop_reason)?;
        expect_eq(
            delta,
            &message.map(|m: &str| m.to_string()),
            &parsed.error_message,
        )?;
        expect_eq(
            delta,
            &vec![Block::Text(String::from("hi"))],
            &parsed.blocks,
        )?;
    }
    Ok(())
}

fn check_refusal_message() -> Result<(), String> {
    let cases: Vec<(&str, &str)> = vec![
        (
            r#"{"stop_reason":"refusal","stop_details":{"type":"refusal","category":"cyber","explanation":"This request asks for malware."}}"#,
            "The model declined the request (category: cyber): This request asks for malware.",
        ),
        (
            r#"{"stop_reason":"refusal","stop_details":{"type":"refusal","category":"bio","explanation":null}}"#,
            "The model declined the request (category: bio)",
        ),
        (
            r#"{"stop_reason":"refusal","stop_details":{"type":"refusal","category":null,"explanation":"Not allowed."}}"#,
            "The model declined the request: Not allowed.",
        ),
        (
            r#"{"stop_reason":"refusal","stop_details":null}"#,
            "The model declined the request",
        ),
    ];
    for (delta, message) in cases {
        let parsed = with_delta(delta);
        expect_eq(delta, &StopReason::Error, &parsed.stop_reason)?;
        expect_eq(delta, &Some(message.to_string()), &parsed.error_message)?;
    }
    Ok(())
}

fn tool_events(pieces: &[&str]) -> AssistantMessage {
    let mut events: Vec<(String, String)> = vec![
        (String::from("message_start"), MESSAGE_START.to_string()),
        (
            String::from("content_block_start"),
            String::from(
                r#"{"type":"content_block_start","index":0,"content_block":{"type":"tool_use","id":"toolu_1","name":"read","input":{}}}"#,
            ),
        ),
    ];
    for piece in pieces {
        let mut data = String::from(
            r#"{"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":"#,
        );
        ri_json::write_escaped(&mut data, piece);
        data.push_str("}}");
        events.push((String::from("content_block_delta"), data));
    }
    events.push((
        String::from("content_block_stop"),
        String::from(r#"{"type":"content_block_stop","index":0}"#),
    ));
    events.push((
        String::from("message_delta"),
        String::from(r#"{"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":9}}"#),
    ));
    events.push((
        String::from("message_stop"),
        String::from(r#"{"type":"message_stop"}"#),
    ));
    let borrowed: Vec<(&str, &str)> = events
        .iter()
        .map(|e: &(String, String)| (e.0.as_str(), e.1.as_str()))
        .collect();
    parse_events(borrowed.as_slice())
}

fn tool_call(message: &AssistantMessage) -> Result<(Json, Option<String>), String> {
    match message.blocks.first() {
        Some(Block::ToolCall {
            arguments,
            arguments_error,
            ..
        }) => Ok((arguments.clone(), arguments_error.clone())),
        _ => Err(format!("expected one tool call, got {:?}", message.blocks)),
    }
}

fn check_tool_arguments_valid() -> Result<(), String> {
    let message = tool_events(&["{\"pa", "th\": \"a.t", "xt\", \"limit\": 1e2}"]);
    expect_eq("stop", &StopReason::ToolUse, &message.stop_reason)?;
    let (arguments, error) = tool_call(&message)?;
    expect_eq("error", &None, &error)?;
    // Numbers come out as JavaScript would write them.
    expect_text(
        "arguments",
        r#"{"path":"a.txt","limit":100}"#,
        ri_json::to_string(&arguments).as_str(),
    )
}

fn check_tool_argument_errors() -> Result<(), String> {
    let cases: Vec<(Vec<&str>, &str, Option<&str>)> = vec![
        (vec![], "{}", None),
        (vec!["  ", "\n"], "{}", None),
        (
            vec!["{\"path\": "],
            "{}",
            Some("Unexpected end of JSON input\n\nReceived arguments:\n{\"path\": "),
        ),
        (
            vec!["{\"path\" \"a\"}"],
            "{}",
            Some(
                "Expected ':' after property name in JSON at position 8 (line 1 column 9)\n\nReceived arguments:\n{\"path\" \"a\"}",
            ),
        ),
        (
            vec!["[1,", "2]"],
            "{}",
            Some("Tool arguments must be a JSON object\n\nReceived arguments:\n[1,2]"),
        ),
        (
            vec!["\"text\""],
            "{}",
            Some("Tool arguments must be a JSON object\n\nReceived arguments:\n\"text\""),
        ),
        (
            vec!["null"],
            "{}",
            Some("Tool arguments must be a JSON object\n\nReceived arguments:\nnull"),
        ),
    ];
    for (pieces, arguments, error) in cases {
        let what = pieces.join("");
        let (parsed, parsed_error) = tool_call(&tool_events(pieces.as_slice()))?;
        expect_text(
            what.as_str(),
            arguments,
            ri_json::to_string(&parsed).as_str(),
        )?;
        expect_eq(
            what.as_str(),
            &error.map(|e: &str| e.to_string()),
            &parsed_error,
        )?;
        let (direct, direct_error) = parse_tool_arguments(what.as_str());
        expect_eq(what.as_str(), &parsed, &direct)?;
        expect_eq(what.as_str(), &parsed_error, &direct_error)?;
    }
    Ok(())
}

fn check_thinking_and_redacted() -> Result<(), String> {
    let message = parse_events(&[
        ("message_start", MESSAGE_START),
        (
            "content_block_start",
            r#"{"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":"","signature":""}}"#,
        ),
        (
            "content_block_delta",
            r#"{"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"Let me "}}"#,
        ),
        (
            "content_block_delta",
            r#"{"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"think."}}"#,
        ),
        (
            "content_block_delta",
            r#"{"type":"content_block_delta","index":0,"delta":{"type":"signature_delta","signature":"c2lnLTE="}}"#,
        ),
        (
            "content_block_stop",
            r#"{"type":"content_block_stop","index":0}"#,
        ),
        (
            "content_block_start",
            r#"{"type":"content_block_start","index":1,"content_block":{"type":"thinking","thinking":"","signature":""}}"#,
        ),
        (
            "content_block_delta",
            r#"{"type":"content_block_delta","index":1,"delta":{"type":"signature_delta","signature":"c2lnLTI="}}"#,
        ),
        (
            "content_block_stop",
            r#"{"type":"content_block_stop","index":1}"#,
        ),
        (
            "content_block_start",
            r#"{"type":"content_block_start","index":2,"content_block":{"type":"redacted_thinking","data":"ZW5jcnlwdGVk"}}"#,
        ),
        (
            "content_block_stop",
            r#"{"type":"content_block_stop","index":2}"#,
        ),
        (
            "content_block_start",
            r#"{"type":"content_block_start","index":3,"content_block":{"type":"text","text":""}}"#,
        ),
        (
            "content_block_delta",
            r#"{"type":"content_block_delta","index":3,"delta":{"type":"text_delta","text":"Done."}}"#,
        ),
        (
            "content_block_stop",
            r#"{"type":"content_block_stop","index":3}"#,
        ),
        (
            "message_delta",
            r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":20}}"#,
        ),
        ("message_stop", r#"{"type":"message_stop"}"#),
    ]);
    let expected = vec![
        Block::Thinking {
            text: String::from("Let me think."),
            signature: String::from("c2lnLTE="),
        },
        Block::Thinking {
            text: String::new(),
            signature: String::from("c2lnLTI="),
        },
        Block::RedactedThinking {
            data: String::from("ZW5jcnlwdGVk"),
        },
        Block::Text(String::from("Done.")),
    ];
    expect_eq("blocks", &expected, &message.blocks)?;
    expect_eq("stop", &StopReason::Stop, &message.stop_reason)
}

fn check_error_event() -> Result<(), String> {
    let data = r#"{"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#;
    let message = parse_events(&[
        ("message_start", MESSAGE_START),
        (
            "content_block_start",
            r#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#,
        ),
        (
            "content_block_delta",
            r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Hel"}}"#,
        ),
        ("error", data),
        ("message_stop", r#"{"type":"message_stop"}"#),
    ]);
    expect_eq("stop", &StopReason::Error, &message.stop_reason)?;
    expect_eq("message", &Some(data.to_string()), &message.error_message)?;
    expect_eq(
        "partial text kept",
        &vec![Block::Text(String::from("Hel"))],
        &message.blocks,
    )
}

fn check_ended_early() -> Result<(), String> {
    let started = parse_events(&[
        ("message_start", MESSAGE_START),
        (
            "message_delta",
            r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"}}"#,
        ),
    ]);
    expect_eq(
        "no message_stop",
        &Some(String::from("Anthropic stream ended before message_stop")),
        &started.error_message,
    )?;
    let empty = parse_events(&[]);
    expect_eq(
        "nothing",
        &Some(String::from("Anthropic stream ended without a stop reason")),
        &empty.error_message,
    )?;
    expect_eq("stop", &StopReason::Error, &empty.stop_reason)
}

fn check_bad_event_data() -> Result<(), String> {
    let message = parse_events(&[
        ("message_start", MESSAGE_START),
        ("content_block_delta", "{nope"),
    ]);
    let text = message.error_message.clone().unwrap_or_default();
    expect_text(
        "message",
        "Could not parse Anthropic SSE event content_block_delta: Expected property name or '}' in JSON at position 1 (line 1 column 2); data={nope; raw=event: content_block_delta\\ndata: {nope",
        text.as_str(),
    )?;
    // A payload without the fields Pi reads fails as JavaScript would.
    let missing = parse_events(&[("message_start", r#"{"type":"message_start"}"#)]);
    expect_eq(
        "missing message",
        &Some(String::from(
            "Cannot read properties of undefined (reading 'id')",
        )),
        &missing.error_message,
    )
}

fn check_ping_and_unknown_events_ignored() -> Result<(), String> {
    let message = parse_events(&[
        ("message_start", MESSAGE_START),
        ("ping", r#"{"type":"ping"}"#),
        ("something_new", "not even json"),
        (
            "content_block_start",
            r#"{"type":"content_block_start","index":0,"content_block":{"type":"server_tool_use","id":"x"}}"#,
        ),
        (
            "content_block_stop",
            r#"{"type":"content_block_stop","index":0}"#,
        ),
        (
            "message_delta",
            r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"}}"#,
        ),
        ("message_stop", r#"{"type":"message_stop"}"#),
    ]);
    expect_eq("stop", &StopReason::Stop, &message.stop_reason)?;
    expect("no blocks", message.blocks.is_empty())
}

fn check_usage() -> Result<(), String> {
    let message = parse_events(&[
        (
            "message_start",
            r#"{"type":"message_start","message":{"id":"m","usage":{"input_tokens":12,"output_tokens":1,"cache_read_input_tokens":100,"cache_creation_input_tokens":null}}}"#,
        ),
        (
            "message_delta",
            r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":42,"cache_creation_input_tokens":7}}"#,
        ),
        ("message_stop", r#"{"type":"message_stop"}"#),
    ]);
    let expected = Usage {
        input: 12,
        output: 42,
        cache_read: 100,
        cache_write: 7,
    };
    expect_eq("usage", &expected, &message.usage)
}

fn check_text_observer() -> Result<(), String> {
    let mut state = StreamState::new();
    let mut observer = Collect {
        text: String::new(),
        thinking: String::new(),
    };
    let events = [
        event("message_start", MESSAGE_START),
        event(
            "content_block_start",
            r#"{"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":""}}"#,
        ),
        event(
            "content_block_delta",
            r#"{"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"hmm"}}"#,
        ),
        event(
            "content_block_start",
            r#"{"type":"content_block_start","index":1,"content_block":{"type":"text","text":""}}"#,
        ),
        event(
            "content_block_delta",
            r#"{"type":"content_block_delta","index":1,"delta":{"type":"text_delta","text":"Hello, "}}"#,
        ),
        event(
            "content_block_delta",
            r#"{"type":"content_block_delta","index":1,"delta":{"type":"text_delta","text":"world"}}"#,
        ),
    ];
    for item in &events {
        state.handle(item, &mut observer);
    }
    expect_eq("text", &String::from("Hello, world"), &observer.text)?;
    expect_eq("thinking", &String::from("hmm"), &observer.thinking)
}
