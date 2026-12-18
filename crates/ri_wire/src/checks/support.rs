//! Helpers shared by the checks. They return `Err(String)` instead of panicking.

use std::fmt::Debug;

use crate::error::Error;
use crate::sse::{SseDecoder, SseEvent};

pub fn expect_eq<T: PartialEq + Debug>(what: &str, expected: &T, actual: &T) -> Result<(), String> {
    if expected == actual {
        Ok(())
    } else {
        Err(format!("{what}: expected {expected:?}, got {actual:?}"))
    }
}

pub fn expect(what: &str, condition: bool) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(format!("{what}: condition was false"))
    }
}

/// Expects an error equal to `expected`.
pub fn expect_error<T: Debug>(
    what: &str,
    result: Result<T, Error>,
    expected: &Error,
) -> Result<(), String> {
    match result {
        Ok(value) => Err(format!(
            "{what}: expected error {expected:?}, got Ok({value:?})"
        )),
        Err(error) => expect_eq(what, expected, &error),
    }
}

/// Expects some error, and returns it for further inspection.
pub fn expect_any_error<T: Debug>(what: &str, result: Result<T, Error>) -> Result<Error, String> {
    match result {
        Ok(value) => Err(format!("{what}: expected an error, got Ok({value:?})")),
        Err(error) => Ok(error),
    }
}

pub fn ev(event: &str, data: &str) -> SseEvent {
    SseEvent {
        event: String::from(event),
        data: String::from(data),
    }
}

/// Joins lines with a separator.
pub fn join_lines(lines: &[&str], separator: &str) -> String {
    let mut text = String::new();
    for (index, line) in lines.iter().enumerate() {
        if index > 0 {
            text.push_str(separator);
        }
        text.push_str(line);
    }
    text
}

/// Splits `bytes` into pieces of `size` bytes (the last may be shorter).
pub fn pieces(bytes: &[u8], size: usize) -> Vec<&[u8]> {
    let mut out: Vec<&[u8]> = Vec::new();
    let mut start = 0usize;
    let step = if size == 0 { 1 } else { size };
    while start < bytes.len() {
        let end = if start + step < bytes.len() {
            start + step
        } else {
            bytes.len()
        };
        if let Some(piece) = bytes.get(start..end) {
            out.push(piece);
        }
        start = end;
    }
    out
}

/// The two halves of `bytes` split at `at`.
pub fn split_at(bytes: &[u8], at: usize) -> Vec<&[u8]> {
    let mut out: Vec<&[u8]> = Vec::new();
    if let Some(first) = bytes.get(..at) {
        out.push(first);
    }
    if let Some(second) = bytes.get(at..) {
        out.push(second);
    }
    out
}

/// Decodes a stream given as pushes, then ends it.
pub fn decode_sse(pushes: &[&[u8]]) -> Result<Vec<SseEvent>, String> {
    let mut decoder = SseDecoder::new();
    let mut events: Vec<SseEvent> = Vec::new();
    for piece in pushes {
        decoder
            .push(piece, &mut events)
            .map_err(|error: Error| format!("push failed: {error}"))?;
    }
    decoder
        .finish(&mut events)
        .map_err(|error: Error| format!("finish failed: {error}"))?;
    Ok(events)
}

/// Checks that `bytes` decodes to `expected` whole, one byte at a time, and split in two at every
/// position.
pub fn expect_sse_all_splits(
    what: &str,
    bytes: &[u8],
    expected: &[SseEvent],
) -> Result<(), String> {
    let expected_events: Vec<SseEvent> = expected.to_vec();
    let whole = decode_sse(&[bytes])?;
    expect_eq(format!("{what} (whole)").as_str(), &expected_events, &whole)?;
    let bytewise = decode_sse(pieces(bytes, 1).as_slice())?;
    expect_eq(
        format!("{what} (byte by byte)").as_str(),
        &expected_events,
        &bytewise,
    )?;
    for at in 0..=bytes.len() {
        let events = decode_sse(split_at(bytes, at).as_slice())?;
        expect_eq(
            format!("{what} (split at {at})").as_str(),
            &expected_events,
            &events,
        )?;
    }
    Ok(())
}
