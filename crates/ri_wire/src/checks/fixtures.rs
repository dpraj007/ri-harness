//! Shared test data: Anthropic event streams and HTTP framings of them.

use crate::sse::SseEvent;

/// The event sequence of Pi's `packages/ai/test/anthropic-sse-parsing.test.ts`
/// (`minimalAnthropicEvents`), with each `data` as `JSON.stringify` writes it.
pub const PI_MINIMAL_EVENTS: &[(&str, &str)] = &[
    (
        "message_start",
        r#"{"type":"message_start","message":{"id":"msg_test","usage":{"input_tokens":12,"output_tokens":0,"cache_read_input_tokens":0,"cache_creation_input_tokens":0}}}"#,
    ),
    (
        "content_block_start",
        r#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#,
    ),
    (
        "content_block_delta",
        r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Hello"}}"#,
    ),
    (
        "content_block_stop",
        r#"{"type":"content_block_stop","index":0}"#,
    ),
    (
        "message_delta",
        r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"input_tokens":12,"output_tokens":5,"cache_read_input_tokens":0,"cache_creation_input_tokens":0}}"#,
    ),
    ("message_stop", r#"{"type":"message_stop"}"#),
];

/// Pi's "ignores unknown SSE events after message_stop" appends these.
pub const PI_TRAILING_UNKNOWN_EVENTS: &[(&str, &str)] =
    &[("done", "[DONE]"), ("proxy.stats", "not json")];

/// A fuller stream in the shape the Anthropic API sends: a ping, text with multi-byte characters,
/// a tool call streamed as partial JSON with escapes, and the closing events.
pub const FULL_STREAM_EVENTS: &[(&str, &str)] = &[
    (
        "message_start",
        r#"{"type":"message_start","message":{"id":"msg_01","type":"message","role":"assistant","model":"claude-test","content":[],"stop_reason":null,"usage":{"input_tokens":25,"output_tokens":1}}}"#,
    ),
    ("ping", r#"{"type": "ping"}"#),
    (
        "content_block_start",
        r#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#,
    ),
    (
        "content_block_delta",
        r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Héllo, wörld "}}"#,
    ),
    (
        "content_block_delta",
        r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"🌍 中文\n"}}"#,
    ),
    (
        "content_block_stop",
        r#"{"type":"content_block_stop","index":0}"#,
    ),
    (
        "content_block_start",
        r#"{"type":"content_block_start","index":1,"content_block":{"type":"tool_use","id":"toolu_01","name":"read","input":{}}}"#,
    ),
    (
        "content_block_delta",
        r#"{"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"{\"path\": \"src/ma"}}"#,
    ),
    (
        "content_block_delta",
        r#"{"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"in.rs\"}"}}"#,
    ),
    (
        "content_block_stop",
        r#"{"type":"content_block_stop","index":1}"#,
    ),
    (
        "message_delta",
        r#"{"type":"message_delta","delta":{"stop_reason":"tool_use","stop_sequence":null},"usage":{"output_tokens":42}}"#,
    ),
    ("message_stop", r#"{"type":"message_stop"}"#),
];

/// The body Pi's `createSseResponse` builds: `event: X\ndata: Y\n` per event, joined with "\n", so
/// the last event has no blank line after it.
pub fn pi_sse_body(events: &[(&str, &str)]) -> String {
    let mut body = String::new();
    for (index, event) in events.iter().enumerate() {
        if index > 0 {
            body.push('\n');
        }
        body.push_str(format!("event: {}\ndata: {}\n", event.0, event.1).as_str());
    }
    body
}

/// The body as the Anthropic API sends it: every event followed by a blank line, with `newline` as
/// the line end.
pub fn api_sse_body(events: &[(&str, &str)], newline: &str) -> String {
    let mut body = String::new();
    for event in events {
        body.push_str(
            format!(
                "event: {}{newline}data: {}{newline}{newline}",
                event.0, event.1
            )
            .as_str(),
        );
    }
    body
}

pub fn expected_events(events: &[(&str, &str)]) -> Vec<SseEvent> {
    let mut out: Vec<SseEvent> = Vec::new();
    for event in events {
        out.push(SseEvent {
            event: String::from(event.0),
            data: String::from(event.1),
        });
    }
    out
}

/// Chunk sizes cycled through when chunk-encoding a body: tiny, odd and larger chunks.
const CHUNK_SIZES: &[usize] = &[1, 7, 64, 3, 200, 2, 31];

/// Encodes `body` with `Transfer-Encoding: chunked`, using varied chunk sizes, lower- and
/// upper-case hex, an extension on every third chunk, and a trailer section.
pub fn chunk_encode(body: &[u8]) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    let mut start = 0usize;
    let mut count = 0usize;
    while start < body.len() {
        let size = CHUNK_SIZES
            .get(count % CHUNK_SIZES.len())
            .copied()
            .unwrap_or(1);
        let end = if start + size < body.len() {
            start + size
        } else {
            body.len()
        };
        let length = end - start;
        let size_line = if matches!(count % 2, 0) {
            format!("{length:x}")
        } else {
            format!("{length:X}")
        };
        out.extend_from_slice(size_line.as_bytes());
        if matches!(count % 3, 0) {
            out.extend_from_slice(b" ;ext=\"a;b\";flag");
        }
        out.extend_from_slice(b"\r\n");
        out.extend_from_slice(body.get(start..end).unwrap_or(b""));
        out.extend_from_slice(b"\r\n");
        start = end;
        count += 1;
    }
    out.extend_from_slice(b"0\r\nx-trailer: done\r\nserver-timing: total;dur=12\r\n\r\n");
    out
}

/// A complete chunked `text/event-stream` response carrying the full stream.
pub fn chunked_sse_response() -> Vec<u8> {
    let mut response: Vec<u8> = Vec::new();
    response.extend_from_slice(
        b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream; charset=utf-8\r\nCache-Control: no-cache\r\n\
          Transfer-Encoding: chunked\r\nrequest-id: req_01\r\n\r\n",
    );
    let body = api_sse_body(FULL_STREAM_EVENTS, "\n");
    response.extend_from_slice(chunk_encode(body.as_bytes()).as_slice());
    response
}
