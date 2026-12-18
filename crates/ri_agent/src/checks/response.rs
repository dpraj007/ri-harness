//! Response assembly: HTTP errors, completion, every split, truncation and random damage.

use crate::anthropic::response::{ResponseAssembler, format_http_error, retry_after_ms};
use crate::checks::golden_data::scenario;
use crate::checks::support::{
    MESSAGE_START, assemble_irregular, assemble_split, expect, expect_eq, expect_text, head_bytes,
    plain_http, sse_http,
};
use crate::types::{AssistantMessage, Block, StopReason};

pub const NAMES: &[&str] = &[
    "response_http_error_json_body",
    "response_http_error_other_bodies",
    "response_retry_after",
    "response_reports_completion",
    "response_interim_head_skipped",
    "response_every_split_same_message",
    "response_every_prefix_is_an_error",
    "response_random_damage_never_panics",
    "response_garbage_never_panics",
];

pub fn run(name: &str) -> Option<Result<(), String>> {
    let result = match name {
        "response_http_error_json_body" => check_http_error_json_body(),
        "response_http_error_other_bodies" => check_http_error_other_bodies(),
        "response_retry_after" => check_retry_after(),
        "response_reports_completion" => check_reports_completion(),
        "response_interim_head_skipped" => check_interim_head_skipped(),
        "response_every_split_same_message" => check_every_split_same_message(),
        "response_every_prefix_is_an_error" => check_every_prefix_is_an_error(),
        "response_random_damage_never_panics" => check_random_damage_never_panics(),
        "response_garbage_never_panics" => check_garbage_never_panics(),
        _ => return None,
    };
    Some(result)
}

fn recorded(name: &str, index: usize) -> Result<Vec<u8>, String> {
    let golden = scenario(name).ok_or(format!("no recording {name}"))?;
    let response = golden.responses.get(index).ok_or("no such response")?;
    Ok(response.bytes())
}

fn check_http_error_json_body() -> Result<(), String> {
    let body = r#"{"type":"error","error":{"type":"overloaded_error","message":"Overloaded"},"request_id":"req_1"}"#;
    let response = assemble_irregular(plain_http("HTTP/1.1 529 ", body).as_slice(), 0);
    expect_eq("status", &Some(529u16), &response.status)?;
    expect_eq("stop", &StopReason::Error, &response.message.stop_reason)?;
    expect_eq(
        "text",
        &Some(format!("529 {body}")),
        &response.message.error_message,
    )?;
    // Pretty-printed JSON is re-serialised compactly, as JSON.stringify does.
    let spaced = "{\n  \"type\": \"error\",\n  \"error\": {\"type\": \"rate_limit_error\", \"message\": \"slow down\"}\n}";
    expect_eq(
        "spaced",
        &String::from(
            r#"429 {"type":"error","error":{"type":"rate_limit_error","message":"slow down"}}"#,
        ),
        &format_http_error(429, spaced.as_bytes()),
    )?;
    // A top-level message member is shown alone.
    expect_eq(
        "message member",
        &String::from("400 bad thing"),
        &format_http_error(400, br#"{"message":"bad thing"}"#),
    )?;
    expect_eq(
        "byte order mark",
        &String::from("400 {\"a\":1}"),
        &format_http_error(400, b"\xEF\xBB\xBF{\"a\": 1}"),
    )
}

fn check_http_error_other_bodies() -> Result<(), String> {
    expect_eq(
        "text body",
        &String::from("502 Bad gateway"),
        &format_http_error(502, b"Bad gateway"),
    )?;
    expect_eq(
        "empty body",
        &String::from("503 status code (no body)"),
        &format_http_error(503, b""),
    )?;
    expect_eq(
        "null body",
        &String::from("500 null"),
        &format_http_error(500, b"null"),
    )?;
    let response = assemble_irregular(plain_http("HTTP/1.1 404 Not Found", "").as_slice(), 3);
    expect_eq(
        "assembled empty",
        &Some(String::from("404 status code (no body)")),
        &response.message.error_message,
    )?;
    let html = assemble_irregular(
        plain_http("HTTP/1.1 502 Bad Gateway", "<html>oops</html>").as_slice(),
        1,
    );
    expect_eq(
        "assembled html",
        &Some(String::from("502 <html>oops</html>")),
        &html.message.error_message,
    )
}

fn check_retry_after() -> Result<(), String> {
    let mut bytes = head_bytes("HTTP/1.1 429 Too Many Requests\ncontent-length: 2\nretry-after: 7");
    bytes.extend_from_slice(b"{}");
    let response = assemble_irregular(bytes.as_slice(), 0);
    expect_eq("header", &Some(String::from("7")), &response.retry_after)?;
    expect_eq("ms", &Some(7000u64), &response.retry_after_ms())?;
    expect_eq(
        "on the message",
        &Some(7000u64),
        &response.message.retry_after_ms,
    )?;
    expect_eq("fraction", &Some(1500u64), &retry_after_ms(Some("1.5")))?;
    expect_eq(
        "date not read",
        &None,
        &retry_after_ms(Some("Wed, 21 Oct 2026 07:28:00 GMT")),
    )?;
    expect_eq("negative", &None, &retry_after_ms(Some("-1")))?;
    expect_eq("absent", &None, &retry_after_ms(None))
}

fn check_reports_completion() -> Result<(), String> {
    let bytes = recorded("plain-answer", 0)?;
    let mut assembler = ResponseAssembler::new();
    let last = bytes.len() - 1;
    for (index, byte) in bytes.iter().enumerate() {
        let done = assembler.push(&[*byte]);
        expect_eq(
            format!("complete after byte {index}").as_str(),
            &(index == last),
            &done,
        )?;
    }
    let response = assembler.finish();
    expect_eq(
        "text",
        &vec![Block::Text(String::from("Hello from the faux model."))],
        &response.message.blocks,
    )?;
    // Bytes after the end are ignored.
    let mut again = ResponseAssembler::new();
    let mut extended = bytes.clone();
    extended.extend_from_slice(b"HTTP/1.1 500 Nope\r\n\r\n");
    expect("complete", again.push(extended.as_slice()))?;
    expect_eq("same message", &response.message, &again.finish().message)
}

fn check_interim_head_skipped() -> Result<(), String> {
    let mut bytes = b"HTTP/1.1 100 Continue\r\n\r\n".to_vec();
    bytes.extend_from_slice(recorded("plain-answer", 0)?.as_slice());
    let response = assemble_irregular(bytes.as_slice(), 2);
    expect_eq("status", &Some(200u16), &response.status)?;
    expect_eq("stop", &StopReason::Stop, &response.message.stop_reason)
}

fn whole(bytes: &[u8]) -> AssistantMessage {
    let mut assembler = ResponseAssembler::new();
    assembler.push(bytes);
    assembler.finish().message
}

fn check_every_split_same_message() -> Result<(), String> {
    for (name, index) in [
        ("multi-tool", 0usize),
        ("edit-flow", 2),
        ("stream-error", 0),
        ("provider-error", 0),
    ] {
        let bytes = recorded(name, index)?;
        let expected = whole(bytes.as_slice());
        for at in 0..=bytes.len() {
            let split = assemble_split(bytes.as_slice(), at).message;
            if split != expected {
                return Err(format!(
                    "{name}: split at {at} gave {split:?}, whole gave {expected:?}"
                ));
            }
        }
    }
    Ok(())
}

fn check_every_prefix_is_an_error() -> Result<(), String> {
    let bytes = recorded("one-tool", 0)?;
    for end in 0..bytes.len() {
        let message = whole(bytes.get(..end).unwrap_or(&[]));
        if message.stop_reason != StopReason::Error {
            return Err(format!(
                "prefix of {end} bytes gave {:?}",
                message.stop_reason
            ));
        }
        let text = message.error_message.unwrap_or_default();
        if !crate::retry::is_retryable_error_text(text.as_str()) {
            return Err(format!("prefix of {end} bytes: {text:?} is not retryable"));
        }
    }
    let complete = whole(bytes.as_slice());
    expect_eq("complete", &StopReason::ToolUse, &complete.stop_reason)
}

/// A small deterministic pseudo-random generator (64-bit LCG).
struct Lcg(u64);

impl Lcg {
    fn next_value(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.next_value() % n as u64) as usize
        }
    }
}

fn damage(bytes: &[u8], rng: &mut Lcg) -> Vec<u8> {
    let mut out = bytes.to_vec();
    let edits = 1 + rng.below(4);
    for _ in 0..edits {
        let at = rng.below(out.len() + 1);
        match rng.below(5) {
            0 => {
                if let Some(byte) = out.get_mut(at) {
                    *byte = (rng.next_value() & 0xFF) as u8;
                }
            }
            1 => out.truncate(at),
            2 => out.insert(at.min(out.len()), (rng.next_value() & 0xFF) as u8),
            3 => {
                let len = rng.below(16);
                let end = (at + len).min(out.len());
                out.drain(at.min(end)..end);
            }
            _ => {
                let pick = [b'\r', b'\n', b':', b'{', b'"', b'0', 0xE2, 0xFF];
                let byte = pick.get(rng.below(pick.len())).copied().unwrap_or(b'x');
                out.insert(at.min(out.len()), byte);
            }
        }
    }
    out
}

fn check_random_damage_never_panics() -> Result<(), String> {
    let sources = [
        recorded("multi-tool", 0)?,
        recorded("edit-flow", 2)?,
        recorded("provider-error", 0)?,
    ];
    let mut rng = Lcg(0x5eed);
    let mut errors = 0usize;
    for round in 0..3000usize {
        let source = sources.get(round % sources.len()).ok_or("no source")?;
        let damaged = damage(source.as_slice(), &mut rng);
        let response = assemble_irregular(damaged.as_slice(), round);
        if response.message.stop_reason == StopReason::Error {
            errors += 1;
            expect(
                "error has text",
                response
                    .message
                    .error_message
                    .as_deref()
                    .is_some_and(|t: &str| !t.is_empty()),
            )?;
        }
    }
    expect("some damage was detected", errors > 0)
}

fn check_garbage_never_panics() -> Result<(), String> {
    let mut rng = Lcg(42);
    for round in 0..500usize {
        let len = rng.below(400);
        let mut bytes: Vec<u8> = Vec::with_capacity(len + 64);
        if round % 2 == 0 {
            bytes.extend_from_slice(b"HTTP/1.1 200 OK\r\ntransfer-encoding: chunked\r\n\r\n");
        }
        for _ in 0..len {
            bytes.push((rng.next_value() & 0xFF) as u8);
        }
        let response = assemble_irregular(bytes.as_slice(), round);
        expect(
            "garbage is an error",
            response.message.stop_reason == StopReason::Error,
        )?;
    }
    // Well-framed SSE carrying nonsense events.
    let nonsense = sse_http(&[
        ("message_start", MESSAGE_START),
        ("content_block_delta", "[[[["),
        ("message_stop", "{}"),
    ]);
    let message = whole(nonsense.as_slice());
    expect_eq("nonsense", &StopReason::Error, &message.stop_reason)?;
    expect_text(
        "first failure wins",
        "Could not parse Anthropic SSE event content_block_delta: Unexpected end of JSON input; data=[[[[; raw=event: content_block_delta\\ndata: [[[[",
        message.error_message.unwrap_or_default().as_str(),
    )
}
