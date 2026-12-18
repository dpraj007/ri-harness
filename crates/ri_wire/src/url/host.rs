//! Host validation: DNS names, dotted-quad IPv4 and bracketed IPv6 literals.

use crate::error::Error;
use crate::url::HostKind;

const MAX_NAME_BYTES: usize = 253;
const MAX_LABEL_BYTES: usize = 63;

fn invalid(reason: &'static str) -> Error {
    Error::InvalidUrl { reason }
}

/// Validates a host and returns it lower-cased with its kind. `bracketed` hosts must be IPv6.
pub(crate) fn parse_host(text: &str, bracketed: bool) -> Result<(String, HostKind), Error> {
    if text.is_empty() {
        return Err(invalid("URL has no host"));
    }
    if bracketed {
        if text.contains('%') {
            return Err(invalid("IPv6 zone identifiers are not supported"));
        }
        if !is_ipv6(text) {
            return Err(invalid("invalid IPv6 address"));
        }
        return Ok((text.to_ascii_lowercase(), HostKind::Ipv6));
    }
    if text.len() > MAX_NAME_BYTES {
        return Err(invalid("host name is longer than 253 characters"));
    }
    let last_label = match text.rfind('.') {
        Some(dot) => text.get(dot + 1..).unwrap_or(""),
        None => text,
    };
    // A name whose last label is numeric would be read as an IPv4 address by other software
    // (WHATWG URL), so it must be a valid one.
    if !last_label.is_empty() && all_digits(last_label) {
        if is_ipv4(text) {
            return Ok((String::from(text), HostKind::Ipv4));
        }
        return Err(invalid(
            "host looks like an IPv4 address but is not a valid one",
        ));
    }
    for label in text.split('.') {
        check_label(label)?;
    }
    Ok((text.to_ascii_lowercase(), HostKind::Name))
}

fn check_label(label: &str) -> Result<(), Error> {
    if label.is_empty() {
        return Err(invalid("host name has an empty label"));
    }
    if label.len() > MAX_LABEL_BYTES {
        return Err(invalid("host name has a label longer than 63 characters"));
    }
    if label.starts_with('-') || label.ends_with('-') {
        return Err(invalid("host name label starts or ends with '-'"));
    }
    for b in label.as_bytes() {
        if !matches!(*b, b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_') {
            return Err(invalid(
                "host name contains a character other than letters, digits, '-', '_' and '.'",
            ));
        }
    }
    Ok(())
}

fn all_digits(text: &str) -> bool {
    for b in text.as_bytes() {
        if !b.is_ascii_digit() {
            return false;
        }
    }
    true
}

/// Four decimal parts, each 0-255, with no leading zeros (which some parsers read as octal).
pub(crate) fn is_ipv4(text: &str) -> bool {
    let mut parts = 0usize;
    for part in text.split('.') {
        parts += 1;
        if parts > 4 || part.is_empty() || part.len() > 3 || !all_digits(part) {
            return false;
        }
        if part.len() > 1 && part.starts_with('0') {
            return false;
        }
        let mut value: u32 = 0;
        for b in part.as_bytes() {
            value = value * 10 + u32::from(*b - b'0');
        }
        if value > 255 {
            return false;
        }
    }
    parts == 4
}

/// RFC 4291 section 2.2 text forms: eight groups, or fewer with one `::`, optionally ending in
/// a dotted-quad IPv4 address that counts as two groups.
pub(crate) fn is_ipv6(text: &str) -> bool {
    match text.split_once("::") {
        Some((head, tail)) => {
            if tail.contains("::") {
                return false;
            }
            let Some(head_groups) = count_groups(head, false) else {
                return false;
            };
            let Some(tail_groups) = count_groups(tail, true) else {
                return false;
            };
            head_groups + tail_groups <= 7
        }
        None => matches!(count_groups(text, true), Some(8)),
    }
}

/// Counts the 16-bit groups in a `:`-separated run. `None` when a group is malformed.
fn count_groups(text: &str, ipv4_may_end: bool) -> Option<usize> {
    if text.is_empty() {
        return Some(0);
    }
    let pieces: Vec<&str> = text.split(':').collect();
    let mut count = 0usize;
    for (index, piece) in pieces.iter().enumerate() {
        let last = index + 1 == pieces.len();
        if last && ipv4_may_end && piece.contains('.') {
            if !is_ipv4(piece) {
                return None;
            }
            count += 2;
            continue;
        }
        if piece.is_empty() || piece.len() > 4 {
            return None;
        }
        for b in piece.as_bytes() {
            if !b.is_ascii_hexdigit() {
                return None;
            }
        }
        count += 1;
    }
    Some(count)
}
