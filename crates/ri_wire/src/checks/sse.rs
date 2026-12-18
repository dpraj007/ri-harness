//! SSE decoder checks: Pi's `packages/ai/test/sse.test.ts` ported, then one check per rule.

use crate::checks::support::{
    decode_sse, ev, expect, expect_eq, expect_error, expect_sse_all_splits, join_lines, pieces,
};
use crate::error::Error;
use crate::sse::{SseDecoder, SseEvent};

pub const NAMES: &[&str] = &[
    "sse_pi_every_chunking_and_line_ending",
    "sse_pi_crlf_split_across_pushes",
    "sse_pi_empty_event_name_not_carried",
    "sse_pi_comment_only_event_dropped",
    "sse_comment_lines_ignored",
    "sse_event_field_sets_name",
    "sse_data_lines_joined",
    "sse_one_space_removed_after_colon",
    "sse_unknown_fields_ignored",
    "sse_blank_line_dispatches",
    "sse_lone_cr_and_mixed_line_ends",
    "sse_utf8_split_across_pushes",
    "sse_invalid_utf8_replaced",
    "sse_leading_bom_skipped",
    "sse_final_event_without_blank_line",
    "sse_event_without_data_dispatched",
    "sse_limit_enforced",
    "sse_large_event_in_many_pushes",
];

pub fn run(name: &str) -> Option<Result<(), String>> {
    let result = match name {
        "sse_pi_every_chunking_and_line_ending" => check_pi_every_chunking_and_line_ending(),
        "sse_pi_crlf_split_across_pushes" => check_pi_crlf_split_across_pushes(),
        "sse_pi_empty_event_name_not_carried" => check_pi_empty_event_name_not_carried(),
        "sse_pi_comment_only_event_dropped" => check_pi_comment_only_event_dropped(),
        "sse_comment_lines_ignored" => check_comment_lines_ignored(),
        "sse_event_field_sets_name" => check_event_field_sets_name(),
        "sse_data_lines_joined" => check_data_lines_joined(),
        "sse_one_space_removed_after_colon" => check_one_space_removed_after_colon(),
        "sse_unknown_fields_ignored" => check_unknown_fields_ignored(),
        "sse_blank_line_dispatches" => check_blank_line_dispatches(),
        "sse_lone_cr_and_mixed_line_ends" => check_lone_cr_and_mixed_line_ends(),
        "sse_utf8_split_across_pushes" => check_utf8_split_across_pushes(),
        "sse_invalid_utf8_replaced" => check_invalid_utf8_replaced(),
        "sse_leading_bom_skipped" => check_leading_bom_skipped(),
        "sse_final_event_without_blank_line" => check_final_event_without_blank_line(),
        "sse_event_without_data_dispatched" => check_event_without_data_dispatched(),
        "sse_limit_enforced" => check_limit_enforced(),
        "sse_large_event_in_many_pushes" => check_large_event_in_many_pushes(),
        _ => return None,
    };
    Some(result)
}

/// Pushes one piece and returns the events it completed.
fn push_one(decoder: &mut SseDecoder, bytes: &[u8]) -> Result<Vec<SseEvent>, String> {
    let mut events: Vec<SseEvent> = Vec::new();
    decoder
        .push(bytes, &mut events)
        .map_err(|error: Error| format!("push failed: {error}"))?;
    Ok(events)
}

fn check_pi_every_chunking_and_line_ending() -> Result<(), String> {
    let lines = [
        ": keepalive",
        "event: delta",
        "data: {\"a\":",
        "data:  \"é\"}",
        "",
        "data: tail",
    ];
    let expected = vec![ev("delta", "{\"a\":\n \"é\"}"), ev("", "tail")];
    for separator in &["\n", "\r\n", "\r"] {
        let text = join_lines(&lines, separator);
        let bytes = text.as_bytes();
        for size in 1..=bytes.len() {
            let events = decode_sse(pieces(bytes, size).as_slice())?;
            expect_eq(
                format!("separator {separator:?}, chunk size {size}").as_str(),
                &expected,
                &events,
            )?;
        }
    }
    Ok(())
}

fn check_pi_crlf_split_across_pushes() -> Result<(), String> {
    let mut decoder = SseDecoder::new();
    let first = push_one(&mut decoder, b"data: a\r")?;
    expect_eq("events after \"data: a\\r\"", &Vec::new(), &first)?;
    let second = push_one(&mut decoder, b"\ndata: b\r\n\r\n")?;
    expect_eq("events after the rest", &vec![ev("", "a\nb")], &second)
}

fn check_pi_empty_event_name_not_carried() -> Result<(), String> {
    let mut decoder = SseDecoder::new();
    let events = push_one(&mut decoder, b"event:\n\ndata: x\n\n")?;
    expect_eq("events", &vec![ev("", "x")], &events)
}

fn check_pi_comment_only_event_dropped() -> Result<(), String> {
    let mut decoder = SseDecoder::new();
    let events = push_one(&mut decoder, b": ping\n\ndata: x\n\n")?;
    expect_eq("events", &vec![ev("", "x")], &events)
}

fn check_comment_lines_ignored() -> Result<(), String> {
    let text = b":\n: one\ndata: a\n:data: not data\n:event: not a name\ndata: b\n\n";
    expect_sse_all_splits("comments", text, &[ev("", "a\nb")])
}

fn check_event_field_sets_name() -> Result<(), String> {
    let text = b"event: first\nevent: second\ndata: x\n\ndata: y\n\nevent:ping\ndata: z\n\n";
    expect_sse_all_splits(
        "event names",
        text,
        &[ev("second", "x"), ev("", "y"), ev("ping", "z")],
    )
}

fn check_data_lines_joined() -> Result<(), String> {
    let text = b"data: one\ndata:\ndata: three\n\ndata\ndata\n\n";
    expect_sse_all_splits("data lines", text, &[ev("", "one\n\nthree"), ev("", "\n")])
}

fn check_one_space_removed_after_colon() -> Result<(), String> {
    let text = b"data:x\n\ndata: x\n\ndata:  x\n\ndata:\tx\n\nevent:  spaced\ndata: \n\n";
    let expected = [
        ev("", "x"),
        ev("", "x"),
        ev("", " x"),
        ev("", "\tx"),
        ev(" spaced", ""),
    ];
    expect_sse_all_splits("space after colon", text, &expected)
}

fn check_unknown_fields_ignored() -> Result<(), String> {
    let text =
        b"id: 7\nretry: 1000\ndata: a\nDATA: upper\nfoo: bar\nid\n\nid: 8\nretry: 5\n\ndata: b\n\n";
    expect_sse_all_splits("unknown fields", text, &[ev("", "a"), ev("", "b")])
}

fn check_blank_line_dispatches() -> Result<(), String> {
    let text = b"\n\ndata: a\n\n\n\ndata: b\n\n\n";
    expect_sse_all_splits("blank lines", text, &[ev("", "a"), ev("", "b")])
}

fn check_lone_cr_and_mixed_line_ends() -> Result<(), String> {
    expect_sse_all_splits(
        "lone CR",
        b"data: a\rdata: b\r\rdata: c\r\r",
        &[ev("", "a\nb"), ev("", "c")],
    )?;
    // CR LF is one line end, LF CR is two, and CR CR is two.
    let mixed = b"event: e\r\ndata: 1\ndata: 2\r\rdata: 3\n\rdata: 4\r\n\r\n";
    expect_sse_all_splits("mixed", mixed, &[ev("e", "1\n2"), ev("", "3"), ev("", "4")])
}

fn check_utf8_split_across_pushes() -> Result<(), String> {
    let text = "event: héllo\ndata: é 中 😀 ü\ndata: 🦀\n\n";
    expect_sse_all_splits(
        "multi-byte text",
        text.as_bytes(),
        &[ev("héllo", "é 中 😀 ü\n🦀")],
    )?;
    // Pushed at every two cut points, so a four-byte sequence can arrive in three pieces.
    let bytes = text.as_bytes();
    for first in 0..bytes.len() {
        for second in first..bytes.len() {
            let pushes = [
                bytes.get(..first).unwrap_or(b""),
                bytes.get(first..second).unwrap_or(b""),
                bytes.get(second..).unwrap_or(b""),
            ];
            let events = decode_sse(&pushes)?;
            expect_eq(
                format!("cut at {first} and {second}").as_str(),
                &vec![ev("héllo", "é 中 😀 ü\n🦀")],
                &events,
            )?;
        }
    }
    Ok(())
}

fn check_invalid_utf8_replaced() -> Result<(), String> {
    expect_sse_all_splits("invalid byte", b"data: a\xffb\n\n", &[ev("", "a\u{fffd}b")])?;
    // A truncated sequence before a line end, and one cut off by the end of the stream.
    expect_sse_all_splits(
        "truncated before LF",
        b"data: \xe2\x82\ndata: x\n\n",
        &[ev("", "\u{fffd}\nx")],
    )?;
    expect_sse_all_splits(
        "truncated at end",
        b"data: ok\ndata: \xf0\x9f\x98",
        &[ev("", "ok\n\u{fffd}")],
    )
}

fn check_leading_bom_skipped() -> Result<(), String> {
    expect_sse_all_splits("BOM", b"\xef\xbb\xbfdata: x\n\n", &[ev("", "x")])?;
    // Only at the start: later it is a U+FEFF character, so `\u{feff}data` is an unknown field.
    expect_sse_all_splits(
        "second BOM",
        b"\xef\xbb\xbfdata: x\n\n\xef\xbb\xbfdata: y\n\n",
        &[ev("", "x")],
    )?;
    // A partial BOM is text.
    expect_sse_all_splits(
        "partial BOM",
        b"\xef\xbbdata: x\n\ndata: y\n\n",
        &[ev("", "y")],
    )?;
    expect_sse_all_splits(
        "partial BOM data",
        b"data: \xef\xbb\n\n",
        &[ev("", "\u{fffd}")],
    )
}

fn check_final_event_without_blank_line() -> Result<(), String> {
    // Pi's `end()` reads the unterminated last line and dispatches the pending event.
    expect_sse_all_splits(
        "no final newline",
        b"data: a\n\nevent: last\ndata: b",
        &[ev("", "a"), ev("last", "b")],
    )?;
    expect_sse_all_splits(
        "no final blank line",
        b"data: a\n\ndata: b\n",
        &[ev("", "a"), ev("", "b")],
    )?;
    expect_sse_all_splits("no final blank line, CR", b"data: b\r", &[ev("", "b")])?;
    let none: Vec<SseEvent> = Vec::new();
    expect_sse_all_splits("only a comment", b": bye", none.as_slice())?;
    // `finish` resets the decoder for a new stream.
    let mut decoder = SseDecoder::new();
    let mut events: Vec<SseEvent> = Vec::new();
    decoder
        .push(b"data: one", &mut events)
        .map_err(|error: Error| error.to_string())?;
    decoder
        .finish(&mut events)
        .map_err(|error: Error| error.to_string())?;
    decoder
        .push(b"\xef\xbb\xbf\ndata: two\n\n", &mut events)
        .map_err(|error: Error| error.to_string())?;
    decoder
        .finish(&mut events)
        .map_err(|error: Error| error.to_string())?;
    expect_eq(
        "events across two streams",
        &vec![ev("", "one"), ev("", "two")],
        &events,
    )
}

fn check_event_without_data_dispatched() -> Result<(), String> {
    // Pi dispatches an event that has a name but no data (the HTML spec would drop it).
    expect_sse_all_splits(
        "name only",
        b"event: ping\n\nevent: x\nid: 1\n\n",
        &[ev("ping", ""), ev("x", "")],
    )
}

fn check_limit_enforced() -> Result<(), String> {
    let mut decoder = SseDecoder::with_limit(16);
    let mut events: Vec<SseEvent> = Vec::new();
    let fits = decoder.push(b"data: 0123456789\n\n", &mut events);
    expect_eq("event within the limit", &Ok(()), &fits)?;
    let too_long = decoder.push(b"data: 0123456789abcdef", &mut events);
    expect_error(
        "unterminated line over the limit",
        too_long,
        &Error::SseEventTooLarge { limit: 16 },
    )?;
    let sticky = decoder.push(b"\n\n", &mut events);
    expect_error(
        "push after the error",
        sticky,
        &Error::SseEventTooLarge { limit: 16 },
    )?;
    expect_eq("events", &vec![ev("", "0123456789")], &events)?;

    // Many short data lines that add up past the limit.
    let mut decoder = SseDecoder::with_limit(16);
    let mut events: Vec<SseEvent> = Vec::new();
    let result = decoder.push(
        b"data: 01234\ndata: 56789\ndata: abcde\ndata: fghij\n",
        &mut events,
    );
    expect_error(
        "accumulated data over the limit",
        result,
        &Error::SseEventTooLarge { limit: 16 },
    )?;
    let finished = decoder.finish(&mut events);
    expect_error(
        "finish after the error",
        finished,
        &Error::SseEventTooLarge { limit: 16 },
    )?;
    expect("no events", events.is_empty())
}

fn check_large_event_in_many_pushes() -> Result<(), String> {
    let payload = "x".repeat(1_000_000);
    let text = format!("event: big\ndata: {payload}\n\n");
    let events = decode_sse(pieces(text.as_bytes(), 997).as_slice())?;
    expect_eq("event count", &1usize, &events.len())?;
    let first = events.first().ok_or(String::from("no event"))?;
    expect_eq("event name", &String::from("big"), &first.event)?;
    expect_eq("data length", &1_000_000usize, &first.data.len())
}
