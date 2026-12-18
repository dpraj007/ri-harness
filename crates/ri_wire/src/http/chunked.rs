//! Incremental decoder for `Transfer-Encoding: chunked` (RFC 9112 section 7.1).
//!
//! Chunk data is copied in bulk; only the short size, CRLF and trailer lines are read byte by byte,
//! so every state survives a split at any byte. Chunk extensions and trailer fields are skipped.
//! Bare LF is accepted wherever CRLF is expected; a CR must be followed by LF.

use crate::ascii::{EMPTY, hex_value, is_field_byte, is_ows};
use crate::error::Error;

/// Cap on one chunk-size line, extensions included.
pub const MAX_CHUNK_LINE_BYTES: usize = 4096;
/// Cap on the whole trailer section.
pub const MAX_TRAILER_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    /// Reading the hex digits of a chunk size.
    Size,
    /// Whitespace after the digits, before `;` or the line end.
    SizeSpace,
    /// Inside a chunk extension.
    Extension,
    /// A CR ended the size line; LF must follow.
    SizeLf,
    /// Inside chunk data.
    Data,
    /// After chunk data: CRLF must follow.
    DataEnd,
    /// A CR followed chunk data; LF must follow.
    DataLf,
    /// Inside a trailer line (or at the start of the blank line that ends the body).
    Trailer,
    /// A CR ended a trailer line; LF must follow.
    TrailerLf,
    Done,
    Failed,
}

/// Decodes a chunked body pushed in pieces.
pub struct ChunkedDecoder {
    state: State,
    size: u64,
    digits: usize,
    line_len: usize,
    remaining: u64,
    trailer_bytes: usize,
}

impl Default for ChunkedDecoder {
    fn default() -> Self {
        ChunkedDecoder::new()
    }
}

impl ChunkedDecoder {
    pub fn new() -> ChunkedDecoder {
        ChunkedDecoder {
            state: State::Size,
            size: 0,
            digits: 0,
            line_len: 0,
            remaining: 0,
            trailer_bytes: 0,
        }
    }

    /// True once the last chunk and the trailer section have been read.
    pub fn is_done(&self) -> bool {
        self.state == State::Done
    }

    /// Decodes `input`, appending chunk data to `out`. Returns how many input bytes were used: all
    /// of them, unless the body ended inside `input`, in which case the rest belongs to whatever
    /// follows the body. After an error every later call fails.
    pub fn push(&mut self, input: &[u8], out: &mut Vec<u8>) -> Result<usize, Error> {
        if self.state == State::Failed {
            return Err(Error::Misuse {
                reason: "push to a chunked decoder that already failed",
            });
        }
        let mut index = 0usize;
        while index < input.len() && self.state != State::Done {
            if self.state == State::Data {
                index += self.copy_data(input.get(index..).unwrap_or(EMPTY), out);
                continue;
            }
            let Some(b) = input.get(index) else {
                break;
            };
            if let Err(error) = self.step(*b) {
                self.state = State::Failed;
                return Err(error);
            }
            index += 1;
        }
        Ok(index)
    }

    fn copy_data(&mut self, available: &[u8], out: &mut Vec<u8>) -> usize {
        let take = if self.remaining < available.len() as u64 {
            self.remaining as usize
        } else {
            available.len()
        };
        out.extend_from_slice(available.get(..take).unwrap_or(EMPTY));
        self.remaining -= take as u64;
        if self.remaining == 0 {
            self.state = State::DataEnd;
        }
        take
    }

    fn step(&mut self, b: u8) -> Result<(), Error> {
        match self.state {
            State::Size | State::SizeSpace | State::Extension => self.size_line(b),
            State::SizeLf => match b {
                b'\n' => {
                    self.end_size_line();
                    Ok(())
                }
                _ => Err(Error::BadChunk {
                    reason: "CR without LF after the chunk size",
                }),
            },
            State::DataEnd => match b {
                b'\r' => {
                    self.state = State::DataLf;
                    Ok(())
                }
                b'\n' => {
                    self.start_size_line();
                    Ok(())
                }
                _ => Err(Error::BadChunk {
                    reason: "chunk data is not followed by CRLF",
                }),
            },
            State::DataLf => match b {
                b'\n' => {
                    self.start_size_line();
                    Ok(())
                }
                _ => Err(Error::BadChunk {
                    reason: "CR without LF after chunk data",
                }),
            },
            State::Trailer => self.trailer(b),
            State::TrailerLf => match b {
                b'\n' => {
                    self.end_trailer_line();
                    Ok(())
                }
                _ => Err(Error::BadChunk {
                    reason: "CR without LF in the trailer section",
                }),
            },
            State::Data | State::Done | State::Failed => Ok(()),
        }
    }

    fn size_line(&mut self, b: u8) -> Result<(), Error> {
        self.line_len += 1;
        if self.line_len > MAX_CHUNK_LINE_BYTES {
            return Err(Error::BadChunk {
                reason: "chunk size line is too long",
            });
        }
        if b == b'\r' || b == b'\n' {
            if self.digits == 0 {
                return Err(Error::BadChunk {
                    reason: "missing chunk size",
                });
            }
            if b == b'\r' {
                self.state = State::SizeLf;
            } else {
                self.end_size_line();
            }
            return Ok(());
        }
        match self.state {
            State::Size => match hex_value(b) {
                Some(digit) => {
                    self.digits += 1;
                    self.size = match self
                        .size
                        .checked_mul(16)
                        .and_then(|value: u64| value.checked_add(digit))
                    {
                        Some(value) => value,
                        None => return Err(Error::ChunkSizeOverflow),
                    };
                    Ok(())
                }
                None => self.after_digits(b),
            },
            State::SizeSpace => self.after_digits(b),
            _ => {
                if is_field_byte(b) {
                    Ok(())
                } else {
                    Err(Error::BadChunk {
                        reason: "control character in a chunk extension",
                    })
                }
            }
        }
    }

    /// A non-digit on the size line: whitespace, then `;` and an extension, are allowed.
    fn after_digits(&mut self, b: u8) -> Result<(), Error> {
        if self.digits == 0 {
            return Err(Error::BadChunk {
                reason: "chunk size is not a hexadecimal number",
            });
        }
        if is_ows(b) {
            self.state = State::SizeSpace;
            Ok(())
        } else if b == b';' {
            self.state = State::Extension;
            Ok(())
        } else {
            Err(Error::BadChunk {
                reason: "chunk size is not a hexadecimal number",
            })
        }
    }

    fn end_size_line(&mut self) {
        self.line_len = 0;
        if self.size == 0 {
            self.state = State::Trailer;
        } else {
            self.remaining = self.size;
            self.state = State::Data;
        }
    }

    fn start_size_line(&mut self) {
        self.state = State::Size;
        self.size = 0;
        self.digits = 0;
        self.line_len = 0;
    }

    fn trailer(&mut self, b: u8) -> Result<(), Error> {
        match b {
            b'\r' => self.state = State::TrailerLf,
            b'\n' => self.end_trailer_line(),
            _ => {
                self.line_len += 1;
                self.trailer_bytes += 1;
                if self.trailer_bytes > MAX_TRAILER_BYTES {
                    return Err(Error::BadChunk {
                        reason: "trailer section is too large",
                    });
                }
            }
        }
        Ok(())
    }

    fn end_trailer_line(&mut self) {
        if self.line_len == 0 {
            self.state = State::Done;
        } else {
            self.line_len = 0;
            self.state = State::Trailer;
        }
    }
}
