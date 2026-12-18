//! Reading JSON string literals.
//!
//! Plain bytes are copied in runs: the scan stops only at `"`, `\` and control bytes, and each run is
//! validated as UTF-8 and appended in one call. None of the stop bytes can occur inside a multi-byte UTF-8
//! sequence, so a run never splits a character.

use crate::error::JsonError;

const REPLACEMENT: char = '\u{FFFD}';

/// Reads the string literal whose opening quote is at `start`. Returns the decoded text and the offset just
/// past the closing quote.
pub(crate) fn read_string(input: &[u8], start: usize) -> Result<(String, usize), JsonError> {
    let mut text = String::new();
    let mut pos = start + 1;
    loop {
        let run_start = pos;
        let rest: &[u8] = slice_or_empty(input.get(pos..));
        let Some(len) = rest
            .iter()
            .position(|b: &u8| *b == b'"' || *b == b'\\' || *b < 0x20)
        else {
            return Err(JsonError::new("unterminated string", input.len()));
        };
        pos += len;
        push_run(&mut text, input, run_start, pos)?;
        match byte_at(input, pos) {
            Some(b'"') => return Ok((text, pos + 1)),
            Some(b'\\') => pos = read_escape(&mut text, input, pos)?,
            _ => return Err(JsonError::new("control character in string", pos)),
        }
    }
}

fn byte_at(input: &[u8], i: usize) -> Option<u8> {
    input.get(i).copied()
}

fn slice_or_empty(slice: Option<&[u8]>) -> &[u8] {
    match slice {
        Some(bytes) => bytes,
        None => b"",
    }
}

/// Appends `input[start..end]`, which must be valid UTF-8.
fn push_run(text: &mut String, input: &[u8], start: usize, end: usize) -> Result<(), JsonError> {
    if start == end {
        return Ok(());
    }
    let run: &[u8] = slice_or_empty(input.get(start..end));
    match std::str::from_utf8(run) {
        Ok(valid) => {
            text.push_str(valid);
            Ok(())
        }
        Err(e) => Err(JsonError::new("invalid UTF-8", start + e.valid_up_to())),
    }
}

/// Decodes the escape whose backslash is at `at` and returns the offset after it.
fn read_escape(text: &mut String, input: &[u8], at: usize) -> Result<usize, JsonError> {
    let code = at + 1;
    let decoded = match byte_at(input, code) {
        None => return Err(JsonError::new("unterminated string", code)),
        Some(b'"') => '"',
        Some(b'\\') => '\\',
        Some(b'/') => '/',
        Some(b'b') => '\u{8}',
        Some(b'f') => '\u{c}',
        Some(b'n') => '\n',
        Some(b'r') => '\r',
        Some(b't') => '\t',
        Some(b'u') => return read_unicode_escape(text, input, at),
        Some(_) => return Err(JsonError::new("invalid escape", code)),
    };
    text.push(decoded);
    Ok(code + 1)
}

/// Decodes `\uXXXX` at `at`, joining a high surrogate with a following `\uXXXX` low surrogate. A surrogate
/// without its partner becomes U+FFFD, as a `TextDecoder` would make it.
fn read_unicode_escape(text: &mut String, input: &[u8], at: usize) -> Result<usize, JsonError> {
    let unit = read_hex4(input, at + 2)?;
    let mut end = at + 6;
    let mut code_point = unit;
    if (0xD800u32..=0xDBFF).contains(&unit) {
        code_point = 0xFFFD;
        if byte_at(input, end) == Some(b'\\') && byte_at(input, end + 1) == Some(b'u') {
            let low = read_hex4(input, end + 2)?;
            if (0xDC00u32..=0xDFFF).contains(&low) {
                code_point = 0x10000 + ((unit - 0xD800) << 10) + (low - 0xDC00);
                end += 6;
            }
        }
    }
    text.push(char::from_u32(code_point).unwrap_or(REPLACEMENT));
    Ok(end)
}

fn read_hex4(input: &[u8], at: usize) -> Result<u32, JsonError> {
    let mut value: u32 = 0;
    for k in at..at + 4 {
        let digit = match byte_at(input, k) {
            None => return Err(JsonError::new("unterminated string", k)),
            Some(b @ b'0'..=b'9') => b - b'0',
            Some(b @ b'a'..=b'f') => b - b'a' + 10,
            Some(b @ b'A'..=b'F') => b - b'A' + 10,
            Some(_) => return Err(JsonError::new("invalid \\u escape", k)),
        };
        value = value * 16 + u32::from(digit);
    }
    Ok(value)
}
