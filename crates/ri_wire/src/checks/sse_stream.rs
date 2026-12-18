//! Whole Anthropic event streams through the SSE decoder, pushed whole, byte by byte and split at
//! every position. Sequences are those of Pi's `packages/ai/test/anthropic-sse-parsing.test.ts`.

use crate::checks::fixtures::{
    FULL_STREAM_EVENTS, PI_MINIMAL_EVENTS, PI_TRAILING_UNKNOWN_EVENTS, api_sse_body,
    expected_events, pi_sse_body,
};
use crate::checks::support::{decode_sse, expect_eq, expect_sse_all_splits, pieces};
use crate::sse::SseEvent;

pub const NAMES: &[&str] = &[
    "sse_stream_pi_minimal_every_split",
    "sse_stream_pi_unknown_events_after_stop",
    "sse_stream_full_whole",
    "sse_stream_full_byte_by_byte",
    "sse_stream_full_every_split",
    "sse_stream_full_crlf_every_split",
    "sse_stream_full_every_chunk_size",
];

pub fn run(name: &str) -> Option<Result<(), String>> {
    let result = match name {
        "sse_stream_pi_minimal_every_split" => check_pi_minimal_every_split(),
        "sse_stream_pi_unknown_events_after_stop" => check_pi_unknown_events_after_stop(),
        "sse_stream_full_whole" => check_full_whole(),
        "sse_stream_full_byte_by_byte" => check_full_byte_by_byte(),
        "sse_stream_full_every_split" => check_full_every_split(),
        "sse_stream_full_crlf_every_split" => check_full_crlf_every_split(),
        "sse_stream_full_every_chunk_size" => check_full_every_chunk_size(),
        _ => return None,
    };
    Some(result)
}

fn check_pi_minimal_every_split() -> Result<(), String> {
    // Pi's body has no blank line after `message_stop`; it is dispatched at end of stream.
    let body = pi_sse_body(PI_MINIMAL_EVENTS);
    expect_sse_all_splits(
        "Pi minimal stream",
        body.as_bytes(),
        expected_events(PI_MINIMAL_EVENTS).as_slice(),
    )
}

fn check_pi_unknown_events_after_stop() -> Result<(), String> {
    let mut events: Vec<(&str, &str)> = PI_MINIMAL_EVENTS.to_vec();
    events.extend_from_slice(PI_TRAILING_UNKNOWN_EVENTS);
    let body = pi_sse_body(events.as_slice());
    // The decoder passes unknown events on; the provider layer ignores them.
    expect_sse_all_splits(
        "Pi stream with trailing unknown events",
        body.as_bytes(),
        expected_events(events.as_slice()).as_slice(),
    )
}

fn full_expected() -> Vec<SseEvent> {
    expected_events(FULL_STREAM_EVENTS)
}

fn check_full_whole() -> Result<(), String> {
    let body = api_sse_body(FULL_STREAM_EVENTS, "\n");
    let events = decode_sse(&[body.as_bytes()])?;
    expect_eq("event count", &FULL_STREAM_EVENTS.len(), &events.len())?;
    expect_eq("events", &full_expected(), &events)
}

fn check_full_byte_by_byte() -> Result<(), String> {
    let body = api_sse_body(FULL_STREAM_EVENTS, "\n");
    let events = decode_sse(pieces(body.as_bytes(), 1).as_slice())?;
    expect_eq("events", &full_expected(), &events)
}

fn check_full_every_split() -> Result<(), String> {
    let body = api_sse_body(FULL_STREAM_EVENTS, "\n");
    expect_sse_all_splits("full stream", body.as_bytes(), full_expected().as_slice())
}

fn check_full_crlf_every_split() -> Result<(), String> {
    let body = api_sse_body(FULL_STREAM_EVENTS, "\r\n");
    expect_sse_all_splits(
        "full stream with CRLF",
        body.as_bytes(),
        full_expected().as_slice(),
    )?;
    let body = api_sse_body(FULL_STREAM_EVENTS, "\r");
    expect_sse_all_splits(
        "full stream with CR",
        body.as_bytes(),
        full_expected().as_slice(),
    )
}

fn check_full_every_chunk_size() -> Result<(), String> {
    let body = api_sse_body(FULL_STREAM_EVENTS, "\r\n");
    let bytes = body.as_bytes();
    let expected = full_expected();
    for size in 1..=bytes.len() {
        let events = decode_sse(pieces(bytes, size).as_slice())?;
        expect_eq(format!("chunk size {size}").as_str(), &expected, &events)?;
    }
    Ok(())
}
