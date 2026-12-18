//! Incremental response-head parser (RFC 9112 sections 2 to 5).
//!
//! Strict where a mistake would change the meaning of the message (status line, header names, bare
//! CR, control characters), tolerant where clients usually are: bare LF line ends are accepted and
//! obsolete line folding is replaced by a space, as RFC 9112 section 5.2 asks of a user agent.

use crate::ascii::{EMPTY, all_field_bytes, is_ows, is_token, push_lossy, quote, trim_ows};
use crate::error::Error;

/// Default cap on the size of a response head.
pub const DEFAULT_MAX_HEAD_BYTES: usize = 64 * 1024;
/// Cap on the number of header lines.
pub const MAX_HEADERS: usize = 256;

const HTTP_1: &[u8] = b"HTTP/1.";

/// A parsed status line and header section.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResponseHead {
    /// The `x` of `HTTP/1.x`: 0 or 1.
    pub minor_version: u8,
    pub status: u16,
    /// The reason phrase; may be empty.
    pub reason: String,
    /// Header names as received, values with surrounding whitespace removed, in order. Repeated
    /// headers are kept as separate entries.
    pub headers: Vec<(String, String)>,
}

impl ResponseHead {
    /// The value of the first header with this name, compared case-insensitively.
    pub fn header(&self, name: &str) -> Option<&str> {
        for header in &self.headers {
            if header.0.eq_ignore_ascii_case(name) {
                return Some(header.1.as_str());
            }
        }
        None
    }

    /// The values of every header with this name, in order.
    pub fn header_values(&self, name: &str) -> Vec<&str> {
        let mut values: Vec<&str> = Vec::new();
        for header in &self.headers {
            if header.0.eq_ignore_ascii_case(name) {
                values.push(header.1.as_str());
            }
        }
        values
    }

    /// A 1xx response other than 101: the real response follows it on the same connection.
    pub fn is_interim(&self) -> bool {
        self.status >= 100 && self.status < 200 && self.status != 101
    }
}

/// The result of a push that completed the head.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedHead {
    pub head: ResponseHead,
    /// How many bytes of the input given to that push belong to the head. The rest is body.
    pub consumed: usize,
}

/// Collects bytes until the blank line that ends a response head, then parses it.
pub struct HeadParser {
    buf: Vec<u8>,
    /// Bytes in the current line so far.
    line_len: usize,
    /// The current line so far is exactly one CR.
    line_is_cr: bool,
    limit: usize,
    finished: bool,
}

impl Default for HeadParser {
    fn default() -> Self {
        HeadParser::new()
    }
}

impl HeadParser {
    pub fn new() -> HeadParser {
        HeadParser::with_limit(DEFAULT_MAX_HEAD_BYTES)
    }

    /// A parser that fails with `HeadTooLarge` when the head needs more than `limit` bytes.
    pub fn with_limit(limit: usize) -> HeadParser {
        HeadParser {
            buf: Vec::new(),
            line_len: 0,
            line_is_cr: false,
            limit,
            finished: false,
        }
    }

    /// Takes the next bytes. Returns `Ok(None)` while the head is incomplete. Each byte is scanned
    /// once; only bytes that belong to the head are kept.
    pub fn push(&mut self, bytes: &[u8]) -> Result<Option<ParsedHead>, Error> {
        if self.finished {
            return Err(Error::Misuse {
                reason: "push to a response-head parser that already finished",
            });
        }
        for (index, b) in bytes.iter().enumerate() {
            if self.buf.len() + index >= self.limit {
                self.finished = true;
                return Err(Error::HeadTooLarge { limit: self.limit });
            }
            if *b != b'\n' {
                self.line_len += 1;
                self.line_is_cr = self.line_len == 1 && *b == b'\r';
                continue;
            }
            if self.line_len == 0 || self.line_is_cr {
                let consumed = index + 1;
                self.buf
                    .extend_from_slice(bytes.get(..consumed).unwrap_or(EMPTY));
                self.finished = true;
                let head = parse_head(self.buf.as_slice())?;
                return Ok(Some(ParsedHead { head, consumed }));
            }
            self.line_len = 0;
            self.line_is_cr = false;
        }
        self.buf.extend_from_slice(bytes);
        Ok(None)
    }
}

/// Splits a head into lines at LF, dropping one CR before each LF.
struct Lines<'a> {
    rest: &'a [u8],
}

impl<'a> Lines<'a> {
    fn next_line(&mut self) -> Option<&'a [u8]> {
        if self.rest.is_empty() {
            return None;
        }
        let mut line = self.rest;
        let mut rest = EMPTY;
        for (index, b) in self.rest.iter().enumerate() {
            if *b == b'\n' {
                line = self.rest.get(..index).unwrap_or(EMPTY);
                rest = self.rest.get(index + 1..).unwrap_or(EMPTY);
                break;
            }
        }
        self.rest = rest;
        if matches!(line.last(), Some(b'\r')) {
            line = line.get(..line.len() - 1).unwrap_or(EMPTY);
        }
        Some(line)
    }
}

fn has_cr(line: &[u8]) -> bool {
    for b in line {
        if *b == b'\r' {
            return true;
        }
    }
    false
}

fn parse_head(buf: &[u8]) -> Result<ResponseHead, Error> {
    let mut lines = Lines { rest: buf };
    let status_line = lines.next_line().unwrap_or(EMPTY);
    let mut head = parse_status_line(status_line)?;
    while let Some(line) = lines.next_line() {
        if line.is_empty() {
            break;
        }
        if has_cr(line) {
            return Err(Error::BadHeaderLine {
                line: quote(line),
                reason: "bare CR inside a line",
            });
        }
        if matches!(line.first(), Some(b) if is_ows(*b)) {
            unfold(&mut head.headers, line)?;
            continue;
        }
        if head.headers.len() >= MAX_HEADERS {
            return Err(Error::TooManyHeaders { limit: MAX_HEADERS });
        }
        head.headers.push(parse_header_line(line)?);
    }
    Ok(head)
}

/// `HTTP/1.x SP 3DIGIT [SP reason]`. The SP before an empty reason may be missing.
fn parse_status_line(line: &[u8]) -> Result<ResponseHead, Error> {
    let bad = |reason: &'static str| Error::BadStatusLine {
        line: quote(line),
        reason,
    };
    match line.get(..HTTP_1.len()) {
        Some(prefix) if prefix == HTTP_1 => {}
        _ => return Err(bad("does not start with HTTP/1.")),
    }
    let minor_version = match line.get(7) {
        Some(b'0') => 0u8,
        Some(b'1') => 1u8,
        _ => return Err(bad("unsupported HTTP version")),
    };
    if !matches!(line.get(8), Some(b' ')) {
        return Err(bad("expected one space after the version"));
    }
    let mut status: u16 = 0;
    for position in 9..12 {
        match line.get(position) {
            Some(b) if b.is_ascii_digit() => status = status * 10 + u16::from(*b - b'0'),
            _ => return Err(bad("status code is not three digits")),
        }
    }
    if !matches!(status, 100..=599) {
        return Err(bad("status code is outside 100-599"));
    }
    let reason_bytes = match line.get(12) {
        None => EMPTY,
        Some(b' ') => line.get(13..).unwrap_or(EMPTY),
        Some(_) => return Err(bad("expected a space after the status code")),
    };
    if has_cr(reason_bytes) || !all_field_bytes(reason_bytes) {
        return Err(bad("reason phrase contains a control character"));
    }
    let mut reason = String::new();
    push_lossy(&mut reason, reason_bytes);
    Ok(ResponseHead {
        minor_version,
        status,
        reason,
        headers: Vec::new(),
    })
}

fn parse_header_line(line: &[u8]) -> Result<(String, String), Error> {
    let mut colon: Option<usize> = None;
    for (index, b) in line.iter().enumerate() {
        if *b == b':' {
            colon = Some(index);
            break;
        }
    }
    let Some(colon) = colon else {
        return Err(Error::BadHeaderLine {
            line: quote(line),
            reason: "no colon",
        });
    };
    let name = line.get(..colon).unwrap_or(EMPTY);
    if !is_token(name) {
        // Covers whitespace before the colon, which RFC 9112 section 5.1 forbids.
        return Err(Error::BadHeaderLine {
            line: quote(line),
            reason: "header name is not a token",
        });
    }
    let value = trim_ows(line.get(colon + 1..).unwrap_or(EMPTY));
    if !all_field_bytes(value) {
        return Err(Error::BadHeaderLine {
            line: quote(name),
            reason: "header value contains a control character",
        });
    }
    let mut name_text = String::new();
    push_lossy(&mut name_text, name);
    let mut value_text = String::new();
    push_lossy(&mut value_text, value);
    Ok((name_text, value_text))
}

/// Obsolete line folding: a line starting with whitespace continues the previous header's value.
fn unfold(headers: &mut [(String, String)], line: &[u8]) -> Result<(), Error> {
    let Some(last) = headers.last_mut() else {
        return Err(Error::BadHeaderLine {
            line: quote(line),
            reason: "continuation line before any header",
        });
    };
    let value = trim_ows(line);
    if !all_field_bytes(value) {
        return Err(Error::BadHeaderLine {
            line: quote(last.0.as_bytes()),
            reason: "header value contains a control character",
        });
    }
    if !value.is_empty() {
        if !last.1.is_empty() {
            last.1.push(' ');
        }
        push_lossy(&mut last.1, value);
    }
    Ok(())
}
