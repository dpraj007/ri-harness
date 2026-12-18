//! Server-sent events decoder, ported from Pi's `packages/ai/src/utils/sse.ts`
//! (MIT, Copyright (c) 2026 Earendil Inc.).
//!
//! Behaviour kept from Pi:
//! - lines end with LF, CRLF or a lone CR, and a CRLF may be split across two pushes;
//! - a blank line dispatches the event; lines starting with `:` are comments;
//! - `event:` sets the event name, `data:` lines are joined with "\n", one space after the colon is
//!   dropped, a line without a colon is a field with an empty value, other fields are ignored;
//! - an event with neither a name nor data is dropped (so a comment-only keepalive yields nothing),
//!   but an event with a name and no `data:` line is dispatched with empty data;
//! - invalid UTF-8 becomes U+FFFD, a leading byte-order mark is skipped (as `TextDecoder` does);
//! - at end of stream an unterminated last line is read, and a last event that was never followed by
//!   a blank line is dispatched.
//!
//! Lines are split on bytes. CR and LF never occur inside a multi-byte UTF-8 sequence, so a sequence
//! split across pushes simply waits in the line buffer, and decoding each whole line gives the same
//! text as Pi's streaming `TextDecoder`. Each pushed byte is scanned once.

use crate::ascii::{EMPTY, push_lossy};
use crate::error::Error;

/// Default cap on one event: its unterminated line plus its accumulated data and name.
pub const DEFAULT_MAX_EVENT_BYTES: usize = 16 * 1024 * 1024;

const BOM: &[u8] = b"\xEF\xBB\xBF";
const FIELD_EVENT: &[u8] = b"event";
const FIELD_DATA: &[u8] = b"data";

/// One dispatched event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SseEvent {
    /// The last `event:` value, or "" when the event had none.
    pub event: String,
    /// The `data:` values joined with "\n".
    pub data: String,
}

/// The fields of the event being built. Kept apart from the line buffer so that a buffered line can
/// be handed to it while both are borrowed.
struct EventBuilder {
    event: String,
    data: String,
    has_data: bool,
    limit: usize,
}

impl EventBuilder {
    fn take_line(&mut self, line: &[u8], out: &mut Vec<SseEvent>) -> Result<(), Error> {
        if line.is_empty() {
            self.dispatch(out);
            return Ok(());
        }
        if matches!(line.first(), Some(b':')) {
            return Ok(());
        }
        let mut field = line;
        let mut value = EMPTY;
        for (index, b) in line.iter().enumerate() {
            if *b == b':' {
                field = line.get(..index).unwrap_or(EMPTY);
                value = line.get(index + 1..).unwrap_or(EMPTY);
                break;
            }
        }
        if matches!(value.first(), Some(b' ')) {
            value = value.get(1..).unwrap_or(EMPTY);
        }
        if field == FIELD_EVENT {
            self.event.clear();
            push_lossy(&mut self.event, value);
        } else if field == FIELD_DATA {
            if self.data.len() + value.len() + 1 > self.limit {
                return Err(Error::SseEventTooLarge { limit: self.limit });
            }
            if self.has_data {
                self.data.push('\n');
            }
            push_lossy(&mut self.data, value);
            self.has_data = true;
        }
        Ok(())
    }

    fn dispatch(&mut self, out: &mut Vec<SseEvent>) {
        if self.event.is_empty() && !self.has_data {
            return;
        }
        // Cloning keeps the buffers' capacity for the next event.
        out.push(SseEvent {
            event: self.event.clone(),
            data: self.data.clone(),
        });
        self.event.clear();
        self.data.clear();
        self.has_data = false;
    }
}

/// Incremental SSE decoder. Push bytes as they arrive, then call `finish` at end of stream.
pub struct SseDecoder {
    /// The unterminated last line.
    line: Vec<u8>,
    /// The last byte seen was CR, so an LF that comes next completes that CRLF.
    after_cr: bool,
    /// Bytes of a leading byte-order mark matched so far.
    bom_matched: usize,
    /// The start of the stream (where a BOM may be) has been passed.
    past_start: bool,
    builder: EventBuilder,
    failed: Option<Error>,
}

impl Default for SseDecoder {
    fn default() -> Self {
        SseDecoder::new()
    }
}

impl SseDecoder {
    pub fn new() -> SseDecoder {
        SseDecoder::with_limit(DEFAULT_MAX_EVENT_BYTES)
    }

    /// A decoder that fails with `SseEventTooLarge` once one event needs more than `limit` bytes.
    pub fn with_limit(limit: usize) -> SseDecoder {
        SseDecoder {
            line: Vec::new(),
            after_cr: false,
            bom_matched: 0,
            past_start: false,
            builder: EventBuilder {
                event: String::new(),
                data: String::new(),
                has_data: false,
                limit,
            },
            failed: None,
        }
    }

    /// Takes the next bytes and appends the events they complete to `out`. After an error every
    /// later call returns the same error.
    pub fn push(&mut self, bytes: &[u8], out: &mut Vec<SseEvent>) -> Result<(), Error> {
        if let Some(error) = &self.failed {
            return Err(error.clone());
        }
        let rest = self.skip_bom(bytes);
        let result = self.scan(rest, out);
        if let Err(error) = &result {
            self.failed = Some(error.clone());
        }
        result
    }

    /// Ends the stream: reads an unterminated last line, dispatches a last event that was not
    /// followed by a blank line, and resets the decoder for a new stream.
    pub fn finish(&mut self, out: &mut Vec<SseEvent>) -> Result<(), Error> {
        let limit = self.builder.limit;
        if let Some(error) = &self.failed {
            let error = error.clone();
            *self = SseDecoder::with_limit(limit);
            return Err(error);
        }
        if !self.past_start {
            self.line
                .extend_from_slice(BOM.get(..self.bom_matched).unwrap_or(EMPTY));
        }
        let mut result = Ok(());
        if !self.line.is_empty() {
            result = self.builder.take_line(self.line.as_slice(), out);
        }
        if result.is_ok() {
            self.builder.dispatch(out);
        }
        *self = SseDecoder::with_limit(limit);
        result
    }

    /// Skips a byte-order mark at the very start of the stream, even when it is split across pushes.
    fn skip_bom<'a>(&mut self, bytes: &'a [u8]) -> &'a [u8] {
        let mut rest = bytes;
        while !self.past_start {
            let Some(b) = rest.first() else {
                return rest;
            };
            match BOM.get(self.bom_matched) {
                Some(expected) if *expected == *b => {
                    self.bom_matched += 1;
                    rest = rest.get(1..).unwrap_or(EMPTY);
                    if self.bom_matched == BOM.len() {
                        self.past_start = true;
                    }
                }
                _ => {
                    // Not a BOM after all: the matched bytes are text. They are not CR or LF, so they
                    // belong at the start of the first line.
                    self.line
                        .extend_from_slice(BOM.get(..self.bom_matched).unwrap_or(EMPTY));
                    self.past_start = true;
                }
            }
        }
        rest
    }

    fn scan(&mut self, bytes: &[u8], out: &mut Vec<SseEvent>) -> Result<(), Error> {
        let mut start = 0usize;
        for (index, b) in bytes.iter().enumerate() {
            let b = *b;
            if b == b'\n' && self.after_cr {
                self.after_cr = false;
                start = index + 1;
                continue;
            }
            self.after_cr = b == b'\r';
            if b == b'\r' || b == b'\n' {
                self.end_line(bytes.get(start..index).unwrap_or(EMPTY), out)?;
                start = index + 1;
            }
        }
        let tail = bytes.get(start..).unwrap_or(EMPTY);
        self.check_line_room(tail.len())?;
        self.line.extend_from_slice(tail);
        Ok(())
    }

    /// Completes the buffered line with `part` and decodes it. Copies only when part of the line
    /// arrived in an earlier push.
    fn end_line(&mut self, part: &[u8], out: &mut Vec<SseEvent>) -> Result<(), Error> {
        self.check_line_room(part.len())?;
        if self.line.is_empty() {
            return self.builder.take_line(part, out);
        }
        self.line.extend_from_slice(part);
        let result = self.builder.take_line(self.line.as_slice(), out);
        self.line.clear();
        result
    }

    fn check_line_room(&self, extra: usize) -> Result<(), Error> {
        let needed = self
            .line
            .len()
            .saturating_add(extra)
            .saturating_add(self.builder.data.len());
        if needed > self.builder.limit {
            return Err(Error::SseEventTooLarge {
                limit: self.builder.limit,
            });
        }
        Ok(())
    }
}
