//! Helpers shared by the checks. They return `Err(String)` instead of panicking.

use std::fmt::Debug;

use crate::anthropic::response::{ModelResponse, ResponseAssembler};
use crate::types::{AssistantMessage, Usage};

pub fn expect(what: &str, condition: bool) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(format!("{what}: condition was false"))
    }
}

pub fn expect_eq<T: PartialEq + Debug>(what: &str, expected: &T, actual: &T) -> Result<(), String> {
    if expected == actual {
        Ok(())
    } else {
        Err(format!("{what}: expected {expected:?}, got {actual:?}"))
    }
}

/// Compares two texts and shows where they first differ.
pub fn expect_text(what: &str, expected: &str, actual: &str) -> Result<(), String> {
    if expected == actual {
        return Ok(());
    }
    let mut at = 0usize;
    for (a, b) in expected.bytes().zip(actual.bytes()) {
        if a != b {
            break;
        }
        at += 1;
    }
    let start = at.saturating_sub(60);
    let window = |text: &str| -> String {
        let bytes = text.as_bytes();
        let end = (at + 60).min(bytes.len());
        String::from_utf8_lossy(bytes.get(start.min(end)..end).unwrap_or(&[])).into_owned()
    };
    Err(format!(
        "{what}: texts differ at byte {at} (lengths {} and {}):\n  expected ...{}...\n  actual   ...{}...",
        expected.len(),
        actual.len(),
        window(expected),
        window(actual)
    ))
}

/// Chunk sizes for feeding a response in small, irregular pieces.
const CHUNK_SIZES: [usize; 11] = [1, 7, 3, 64, 2, 13, 5, 211, 17, 1, 40];

/// Feeds `bytes` to a new assembler in irregular chunks, stopping when it reports the end.
pub fn assemble_irregular(bytes: &[u8], first_size: usize) -> ModelResponse {
    let mut assembler = ResponseAssembler::new();
    let mut pos = 0usize;
    let mut turn = first_size;
    while pos < bytes.len() {
        let size = CHUNK_SIZES
            .get(turn % CHUNK_SIZES.len())
            .copied()
            .unwrap_or(1);
        turn += 1;
        let end = (pos + size).min(bytes.len());
        let done = assembler.push(bytes.get(pos..end).unwrap_or(&[]));
        pos = end;
        if done {
            break;
        }
    }
    assembler.finish()
}

/// Feeds `bytes` in two pushes split at `at`.
pub fn assemble_split(bytes: &[u8], at: usize) -> ModelResponse {
    let mut assembler = ResponseAssembler::new();
    let cut = at.min(bytes.len());
    if !assembler.push(bytes.get(..cut).unwrap_or(&[])) {
        assembler.push(bytes.get(cut..).unwrap_or(&[]));
    }
    assembler.finish()
}

/// A complete 200 SSE response, chunked one event per chunk, from LF-only `event:`/`data:` frames.
pub fn sse_http(events: &[(&str, &str)]) -> Vec<u8> {
    let mut body = String::new();
    for (name, data) in events {
        body.push_str(format!("event: {name}\ndata: {data}\n\n").as_str());
    }
    chunked_http(
        "HTTP/1.1 200 OK\ncontent-type: text/event-stream\ntransfer-encoding: chunked",
        body.as_str(),
    )
}

/// `head` (LF-separated lines) with CRLFs, then `body` split into one chunk per SSE frame.
pub fn chunked_http(head: &str, body: &str) -> Vec<u8> {
    let mut out: Vec<u8> = head_bytes(head);
    let mut rest = body;
    while !rest.is_empty() {
        let end = rest
            .find("\n\n")
            .map(|i: usize| i + 2)
            .unwrap_or(rest.len());
        let frame = rest.get(..end).unwrap_or("");
        out.extend_from_slice(format!("{:x}\r\n", frame.len()).as_bytes());
        out.extend_from_slice(frame.as_bytes());
        out.extend_from_slice(b"\r\n");
        rest = rest.get(end..).unwrap_or("");
    }
    out.extend_from_slice(b"0\r\n\r\n");
    out
}

/// `head` (LF-separated lines) with CRLFs and the blank line that ends it.
pub fn head_bytes(head: &str) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    for line in head.split('\n') {
        out.extend_from_slice(line.as_bytes());
        out.extend_from_slice(b"\r\n");
    }
    out.extend_from_slice(b"\r\n");
    out
}

/// A non-2xx response with a `content-length` body.
pub fn plain_http(status_line: &str, body: &str) -> Vec<u8> {
    let head = format!(
        "{status_line}\ncontent-type: application/json\ncontent-length: {}",
        body.len()
    );
    let mut out = head_bytes(head.as_str());
    out.extend_from_slice(body.as_bytes());
    out
}

/// A `message_start` event's data with zero usage.
pub const MESSAGE_START: &str = r#"{"type":"message_start","message":{"id":"msg_1","type":"message","role":"assistant","content":[],"usage":{"input_tokens":5,"output_tokens":1}}}"#;

/// An assistant message with the given blocks that stopped normally.
pub fn assistant(
    blocks: Vec<crate::types::Block>,
    stop: crate::types::StopReason,
) -> AssistantMessage {
    AssistantMessage {
        blocks,
        stop_reason: stop,
        error_message: None,
        usage: Usage::default(),
        retry_after_ms: None,
    }
}
