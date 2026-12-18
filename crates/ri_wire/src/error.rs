//! The one error type of this crate.
//!
//! Messages never quote header values or URLs: those often carry API keys. Quoted network bytes are
//! escaped and truncated (see `ascii::quote`).

use std::fmt;

/// Everything that can go wrong while decoding or encoding wire formats.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// An SSE line or event grew past the decoder's limit.
    SseEventTooLarge { limit: usize },
    /// The response head did not end within the limit.
    HeadTooLarge { limit: usize },
    /// The response head has more header lines than allowed.
    TooManyHeaders { limit: usize },
    /// The status line is malformed. `line` is escaped and truncated.
    BadStatusLine { line: String, reason: &'static str },
    /// A header line is malformed. `line` is escaped and truncated.
    BadHeaderLine { line: String, reason: &'static str },
    /// A `Content-Length` header is not a number, or several disagree.
    BadContentLength { value: String },
    /// A `Transfer-Encoding` this client cannot decode, or a malformed list of codings.
    UnsupportedTransferEncoding { value: String },
    /// A chunked body is malformed.
    BadChunk { reason: &'static str },
    /// A chunk size does not fit in 64 bits.
    ChunkSizeOverflow,
    /// The stream ended before the body was complete.
    IncompleteBody { detail: String },
    /// A request that cannot be written safely (for example a header value with a line break).
    InvalidRequest { reason: String },
    /// A URL that is malformed or not supported.
    InvalidUrl { reason: &'static str },
    /// A decoder was used after it finished or failed.
    Misuse { reason: &'static str },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::SseEventTooLarge { limit } => {
                write!(
                    f,
                    "server-sent event is larger than the limit of {limit} bytes"
                )
            }
            Error::HeadTooLarge { limit } => {
                write!(
                    f,
                    "HTTP response head is larger than the limit of {limit} bytes"
                )
            }
            Error::TooManyHeaders { limit } => {
                write!(f, "HTTP response has more than {limit} header lines")
            }
            Error::BadStatusLine { line, reason } => {
                write!(f, "malformed HTTP status line {line}: {reason}")
            }
            Error::BadHeaderLine { line, reason } => {
                write!(f, "malformed HTTP header line {line}: {reason}")
            }
            Error::BadContentLength { value } => {
                write!(f, "invalid Content-Length header {value}")
            }
            Error::UnsupportedTransferEncoding { value } => {
                write!(f, "unsupported Transfer-Encoding {value}")
            }
            Error::BadChunk { reason } => write!(f, "malformed chunked body: {reason}"),
            Error::ChunkSizeOverflow => write!(
                f,
                "malformed chunked body: chunk size does not fit in 64 bits"
            ),
            Error::IncompleteBody { detail } => {
                write!(
                    f,
                    "connection closed before the response body was complete: {detail}"
                )
            }
            Error::InvalidRequest { reason } => write!(f, "invalid HTTP request: {reason}"),
            Error::InvalidUrl { reason } => write!(f, "invalid URL: {reason}"),
            Error::Misuse { reason } => write!(f, "decoder misuse: {reason}"),
        }
    }
}
