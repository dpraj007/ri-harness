//! Request serialisation.
//!
//! Policy: anything that could break the message framing is rejected, not sanitised. A method or
//! header name that is not a token, a target with whitespace, control or non-ASCII bytes, or a header
//! value with CR, LF, NUL or another control character is an error, and nothing is written. Silently
//! rewriting a header value (an API key, say) would send something the caller did not ask for.
//! Error messages name the header but never quote its value, since values often hold credentials.

use crate::ascii::{all_field_bytes, is_token, parse_decimal};
use crate::error::Error;

/// Cap on the number of caller-supplied headers.
pub const MAX_REQUEST_HEADERS: usize = 256;

/// What the caller's headers say about framing.
struct HeaderSummary {
    host_count: usize,
    content_length: Option<u64>,
    content_length_count: usize,
    has_transfer_encoding: bool,
}

/// Appends a complete HTTP/1.1 request to `out`.
///
/// Headers are written in the given order with the given case, as `name: value`. The caller must
/// supply exactly one `host` header (see `Url::host_header`). When the body is non-empty and the
/// caller gave neither `content-length` nor `transfer-encoding`, a `content-length` header is added
/// after the caller's headers. A caller-supplied `content-length` must equal the body length. With a
/// caller-supplied `transfer-encoding` the body is written as given (the caller has framed it).
///
/// On error `out` is left unchanged.
pub fn write_request(
    out: &mut Vec<u8>,
    method: &str,
    target: &str,
    headers: &[(String, String)],
    body: &[u8],
) -> Result<(), Error> {
    let add_length = check_request(method, target, headers, body)?;
    let length_text = body.len().to_string();
    out.extend_from_slice(method.as_bytes());
    out.push(b' ');
    out.extend_from_slice(target.as_bytes());
    out.extend_from_slice(b" HTTP/1.1\r\n");
    for header in headers {
        out.extend_from_slice(header.0.as_bytes());
        out.extend_from_slice(b": ");
        out.extend_from_slice(header.1.as_bytes());
        out.extend_from_slice(b"\r\n");
    }
    if add_length {
        out.extend_from_slice(b"content-length: ");
        out.extend_from_slice(length_text.as_bytes());
        out.extend_from_slice(b"\r\n");
    }
    out.extend_from_slice(b"\r\n");
    out.extend_from_slice(body);
    Ok(())
}

fn invalid(reason: String) -> Error {
    Error::InvalidRequest { reason }
}

/// Validates the whole request before anything is written. Returns whether to add `content-length`.
fn check_request(
    method: &str,
    target: &str,
    headers: &[(String, String)],
    body: &[u8],
) -> Result<bool, Error> {
    if !is_token(method.as_bytes()) {
        return Err(invalid(String::from(
            "method is empty or contains characters not allowed in a token",
        )));
    }
    check_target(target)?;
    if headers.len() > MAX_REQUEST_HEADERS {
        return Err(invalid(format!("more than {MAX_REQUEST_HEADERS} headers")));
    }
    let summary = summarise_headers(headers)?;
    if summary.host_count != 1 {
        return Err(invalid(format!(
            "expected exactly one host header, found {}",
            summary.host_count
        )));
    }
    if summary.has_transfer_encoding && summary.content_length_count > 0 {
        return Err(invalid(String::from(
            "both content-length and transfer-encoding are set",
        )));
    }
    if summary.content_length_count > 1 {
        return Err(invalid(String::from("more than one content-length header")));
    }
    if let Some(length) = summary.content_length {
        let body_length = body.len() as u64;
        if length != body_length {
            return Err(invalid(format!(
                "content-length header says {length} but the body has {body_length} bytes"
            )));
        }
    }
    Ok(summary.content_length_count == 0 && !summary.has_transfer_encoding && !body.is_empty())
}

/// The target must be one non-empty run of visible ASCII: no space, control or non-ASCII byte can
/// end the request line early or smuggle a header in.
fn check_target(target: &str) -> Result<(), Error> {
    if target.is_empty() {
        return Err(invalid(String::from("request target is empty")));
    }
    for b in target.as_bytes() {
        if *b < 0x21 || *b > 0x7e {
            return Err(invalid(String::from(
                "request target contains whitespace, a control character or non-ASCII bytes",
            )));
        }
    }
    Ok(())
}

fn summarise_headers(headers: &[(String, String)]) -> Result<HeaderSummary, Error> {
    let mut summary = HeaderSummary {
        host_count: 0,
        content_length: None,
        content_length_count: 0,
        has_transfer_encoding: false,
    };
    for header in headers {
        let name = header.0.as_str();
        let value = header.1.as_str();
        if !is_token(name.as_bytes()) {
            return Err(invalid(String::from(
                "a header name is empty or contains characters not allowed in a token",
            )));
        }
        if !all_field_bytes(value.as_bytes()) {
            return Err(invalid(format!(
                "the value of header {name} contains CR, LF or another control character"
            )));
        }
        if name.eq_ignore_ascii_case("host") {
            summary.host_count += 1;
        } else if name.eq_ignore_ascii_case("content-length") {
            summary.content_length_count += 1;
            match parse_decimal(value.trim().as_bytes()) {
                Some(length) => summary.content_length = Some(length),
                None => {
                    return Err(invalid(String::from(
                        "content-length header is not a decimal number",
                    )));
                }
            }
        } else if name.eq_ignore_ascii_case("transfer-encoding") {
            summary.has_transfer_encoding = true;
        }
    }
    Ok(summary)
}
