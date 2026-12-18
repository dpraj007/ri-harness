//! One reader for the three ways a response body can be delimited.

use crate::ascii::EMPTY;
use crate::error::Error;
use crate::http::chunked::ChunkedDecoder;
use crate::http::framing::BodyFraming;

enum Mode {
    Empty,
    Length { remaining: u64 },
    Chunked(ChunkedDecoder),
    UntilClose,
}

/// Turns received bytes into body bytes, whatever the framing.
pub struct BodyReader {
    mode: Mode,
    done: bool,
    leftover: usize,
}

impl BodyReader {
    pub fn new(framing: BodyFraming) -> BodyReader {
        let (mode, done) = match framing {
            BodyFraming::Empty => (Mode::Empty, true),
            BodyFraming::ContentLength(length) => (Mode::Length { remaining: length }, length == 0),
            BodyFraming::Chunked => (Mode::Chunked(ChunkedDecoder::new()), false),
            BodyFraming::UntilClose => (Mode::UntilClose, false),
        };
        BodyReader {
            mode,
            done,
            leftover: 0,
        }
    }

    /// Appends the body bytes in `input` to `out`. Returns `Ok(true)` once the body is complete.
    /// Bytes after the end of the body are not part of it; they are counted by `leftover`.
    pub fn push(&mut self, input: &[u8], out: &mut Vec<u8>) -> Result<bool, Error> {
        if self.done {
            self.leftover = self.leftover.saturating_add(input.len());
            return Ok(true);
        }
        let used = match &mut self.mode {
            Mode::Empty => 0,
            Mode::Length { remaining } => {
                let take = if *remaining < input.len() as u64 {
                    *remaining as usize
                } else {
                    input.len()
                };
                out.extend_from_slice(input.get(..take).unwrap_or(EMPTY));
                *remaining -= take as u64;
                take
            }
            Mode::Chunked(decoder) => decoder.push(input, out)?,
            Mode::UntilClose => {
                out.extend_from_slice(input);
                input.len()
            }
        };
        self.done = match &self.mode {
            Mode::Empty => true,
            Mode::Length { remaining } => *remaining == 0,
            Mode::Chunked(decoder) => decoder.is_done(),
            Mode::UntilClose => false,
        };
        self.leftover = self
            .leftover
            .saturating_add(input.len().saturating_sub(used));
        Ok(self.done)
    }

    /// The connection was closed. Completes an until-close body; fails if a chunked or
    /// content-length body is incomplete.
    pub fn finish(&mut self) -> Result<(), Error> {
        if self.done {
            return Ok(());
        }
        match &self.mode {
            Mode::Empty | Mode::UntilClose => {
                self.done = true;
                Ok(())
            }
            Mode::Length { remaining } => Err(Error::IncompleteBody {
                detail: format!("{remaining} bytes of the content-length body are missing"),
            }),
            Mode::Chunked(_) => Err(Error::IncompleteBody {
                detail: String::from("the chunked body ended before its last chunk"),
            }),
        }
    }

    /// True once the body is complete.
    pub fn is_done(&self) -> bool {
        self.done
    }

    /// How many pushed bytes came after the end of the body.
    pub fn leftover(&self) -> usize {
        self.leftover
    }
}
