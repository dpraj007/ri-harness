//! Choosing how a response body is delimited (RFC 9112 section 6.3).

use crate::ascii::{eq_ignore_case, parse_decimal, quote, trim_ows};
use crate::error::Error;
use crate::http::head::ResponseHead;

const CHUNKED: &[u8] = b"chunked";
const IDENTITY: &[u8] = b"identity";

/// How the body of a response ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BodyFraming {
    /// No body at all.
    Empty,
    /// `Transfer-Encoding: chunked`.
    Chunked,
    /// Exactly this many bytes.
    ContentLength(u64),
    /// Everything until the server closes the connection.
    UntilClose,
}

/// Decides the framing of the response to a request made with `request_method`.
///
/// Order, as in RFC 9112 section 6.3: no body for HEAD, 1xx, 204, 304 and a 2xx answer to CONNECT;
/// then `Transfer-Encoding` (which overrides `Content-Length`); then `Content-Length`; otherwise
/// until close. Transfer codings other than `chunked` are refused because this crate cannot decode
/// them; a client should not advertise them.
pub fn body_framing(request_method: &str, head: &ResponseHead) -> Result<BodyFraming, Error> {
    let status = head.status;
    if request_method.eq_ignore_ascii_case("HEAD")
        || matches!(status, 100..=199)
        || status == 204
        || status == 304
        || (request_method.eq_ignore_ascii_case("CONNECT") && matches!(status, 200..=299))
    {
        return Ok(BodyFraming::Empty);
    }
    let codings = head.header_values("transfer-encoding");
    if !codings.is_empty() {
        return transfer_framing(codings.as_slice());
    }
    let lengths = head.header_values("content-length");
    if !lengths.is_empty() {
        return Ok(BodyFraming::ContentLength(content_length(
            lengths.as_slice(),
        )?));
    }
    Ok(BodyFraming::UntilClose)
}

/// Reads every `Transfer-Encoding` line as one comma-separated list. Only `chunked`, once and last,
/// is accepted (with `identity` ignored).
fn transfer_framing(values: &[&str]) -> Result<BodyFraming, Error> {
    let mut chunked_seen = false;
    let mut any = false;
    for value in values {
        for item in value.split(',') {
            let coding_bytes = trim_ows(item.as_bytes());
            if coding_bytes.is_empty() {
                continue;
            }
            any = true;
            if chunked_seen {
                return Err(Error::UnsupportedTransferEncoding {
                    value: quote(value.as_bytes()),
                });
            }
            let name = coding_name(coding_bytes);
            if eq_ignore_case(name, CHUNKED) {
                chunked_seen = true;
            } else if !eq_ignore_case(name, IDENTITY) {
                return Err(Error::UnsupportedTransferEncoding {
                    value: quote(value.as_bytes()),
                });
            }
        }
    }
    if !any {
        return Err(Error::UnsupportedTransferEncoding {
            value: String::from("\"\" (empty)"),
        });
    }
    if chunked_seen {
        Ok(BodyFraming::Chunked)
    } else {
        Ok(BodyFraming::UntilClose)
    }
}

/// The coding name without transfer parameters (`gzip;q=1` gives `gzip`).
fn coding_name(coding: &[u8]) -> &[u8] {
    for (index, b) in coding.iter().enumerate() {
        if *b == b';' {
            return trim_ows(coding.get(..index).unwrap_or(coding));
        }
    }
    coding
}

/// Every `Content-Length` value, including comma-separated repeats, must be the same number
/// (RFC 9112 section 6.3, item 5).
fn content_length(values: &[&str]) -> Result<u64, Error> {
    let mut length: Option<u64> = None;
    for value in values {
        for item in value.split(',') {
            let parsed = match parse_decimal(trim_ows(item.as_bytes())) {
                Some(number) => number,
                None => {
                    return Err(Error::BadContentLength {
                        value: quote(value.as_bytes()),
                    });
                }
            };
            match length {
                Some(previous) if previous != parsed => {
                    return Err(Error::BadContentLength {
                        value: quote(value.as_bytes()),
                    });
                }
                _ => length = Some(parsed),
            }
        }
    }
    match length {
        Some(number) => Ok(number),
        None => Err(Error::BadContentLength {
            value: String::from("\"\" (empty)"),
        }),
    }
}
