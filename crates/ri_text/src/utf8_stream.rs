//! Streaming UTF-8 decoding that matches the WHATWG `TextDecoder` Pi's bash tool uses
//! (`new TextDecoder()` with `decode(chunk, { stream: true })`, then `decode()` to flush).
//!
//! Behaviour reproduced from Pi's `packages/coding-agent/src/core/tools/output-accumulator.ts`
//! (MIT, Copyright (c) 2026 Earendil Inc.):
//! - an incomplete sequence at the end of a chunk is held back until the next chunk;
//! - invalid bytes become U+FFFD, one per maximal invalid subpart (`String::from_utf8_lossy` follows
//!   the same rule, and splitting only before a still-valid incomplete sequence keeps it unchanged);
//! - a byte order mark at the very start of the stream is dropped (the decoder's default
//!   `ignoreBOM: false`), and one anywhere else is kept;
//! - `finish` turns a held incomplete sequence into one U+FFFD.

/// Incremental UTF-8 decoder. Feed it chunks with `decode`, then call `finish` once.
#[derive(Debug, Clone, Default)]
pub struct Utf8StreamDecoder {
    pending: Vec<u8>,
    seen_text: bool,
}

/// Whether `second` may follow the lead byte `lead` in well-formed UTF-8.
fn second_byte_ok(lead: u8, second: u8) -> bool {
    match lead {
        0xE0 => (0xA0..=0xBF).contains(&second),
        0xED => (0x80..=0x9F).contains(&second),
        0xF0 => (0x90..=0xBF).contains(&second),
        0xF4 => (0x80..=0x8F).contains(&second),
        _ => (0x80..=0xBF).contains(&second),
    }
}

/// The length of a trailing sequence that is a valid but incomplete start of a character: the bytes a
/// streaming decoder must hold back. 0 when the input ends on a complete or invalid sequence.
fn incomplete_suffix_len(bytes: &[u8]) -> usize {
    let len = bytes.len();
    let mut back: usize = 1;
    while back <= 3 && back <= len {
        let byte = match bytes.get(len - back) {
            Some(value) => *value,
            None => return 0,
        };
        if byte & 0xC0 == 0x80 {
            back += 1;
            continue;
        }
        let needed: usize = match byte {
            0xC2..=0xDF => 2,
            0xE0..=0xEF => 3,
            0xF0..=0xF4 => 4,
            _ => return 0,
        };
        if back >= needed {
            return 0;
        }
        if back >= 2 {
            let second = match bytes.get(len - back + 1) {
                Some(value) => *value,
                None => return 0,
            };
            if !second_byte_ok(byte, second) {
                return 0;
            }
        }
        return back;
    }
    0
}

impl Utf8StreamDecoder {
    pub fn new() -> Self {
        Utf8StreamDecoder {
            pending: Vec::new(),
            seen_text: false,
        }
    }

    /// Decodes one chunk, holding back a trailing incomplete character.
    pub fn decode(&mut self, chunk: &[u8]) -> String {
        let mut bytes: Vec<u8> = Vec::with_capacity(self.pending.len() + chunk.len());
        bytes.extend_from_slice(self.pending.as_slice());
        bytes.extend_from_slice(chunk);
        let keep = incomplete_suffix_len(bytes.as_slice());
        self.pending = bytes.split_off(bytes.len() - keep);
        self.emit(bytes.as_slice())
    }

    /// Flushes a held incomplete character (as U+FFFD). Further `decode` calls start a new stream
    /// position but do not drop a byte order mark again.
    pub fn finish(&mut self) -> String {
        let pending = self.pending.split_off(0);
        self.emit(pending.as_slice())
    }

    fn emit(&mut self, bytes: &[u8]) -> String {
        let text = String::from_utf8_lossy(bytes).into_owned();
        if self.seen_text || text.is_empty() {
            return text;
        }
        self.seen_text = true;
        match text.strip_prefix('\u{FEFF}') {
            Some(rest) => rest.to_string(),
            None => text,
        }
    }
}
