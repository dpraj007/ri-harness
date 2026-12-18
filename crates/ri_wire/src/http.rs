//! HTTP/1.1 client-side message handling: writing requests, and reading response heads and bodies
//! incrementally.
//!
//! The usual flow for one response:
//! 1. push received bytes into a [`HeadParser`] until it returns a [`ParsedHead`];
//! 2. if the status is 1xx (other than 101), start a new `HeadParser` on the remaining bytes;
//! 3. pick the framing with [`body_framing`], wrap it in a [`BodyReader`], and push the rest of
//!    that push's bytes (from `consumed` on) and every later read into it;
//! 4. at end of stream call [`BodyReader::finish`], which fails if a framed body was cut short.

mod body;
mod chunked;
mod framing;
mod head;
mod request;

pub use body::BodyReader;
pub use chunked::{ChunkedDecoder, MAX_CHUNK_LINE_BYTES, MAX_TRAILER_BYTES};
pub use framing::{BodyFraming, body_framing};
pub use head::{DEFAULT_MAX_HEAD_BYTES, HeadParser, MAX_HEADERS, ParsedHead, ResponseHead};
pub use request::{MAX_REQUEST_HEADERS, write_request};
