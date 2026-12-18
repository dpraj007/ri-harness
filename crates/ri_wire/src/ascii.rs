//! Byte-class helpers shared by the parsers. Written as plain loops and `match`es over `u8` so that
//! no std method lookup is involved (dialect guide section 3.1).

/// An empty slice with a `'static` lifetime, for `get(..).unwrap_or(EMPTY)`.
pub(crate) const EMPTY: &[u8] = b"";

/// How many input bytes an error message quotes before it cuts off.
const MAX_QUOTED: usize = 64;

/// `tchar` of RFC 9110 section 5.6.2: the characters of a token (method, header name, coding).
pub(crate) fn is_tchar(b: u8) -> bool {
    matches!(
        b,
        b'a'..=b'z'
            | b'A'..=b'Z'
            | b'0'..=b'9'
            | b'!'
            | b'#'
            | b'$'
            | b'%'
            | b'&'
            | b'\''
            | b'*'
            | b'+'
            | b'-'
            | b'.'
            | b'^'
            | b'_'
            | b'`'
            | b'|'
            | b'~'
    )
}

/// A non-empty run of `tchar`.
pub(crate) fn is_token(bytes: &[u8]) -> bool {
    if bytes.is_empty() {
        return false;
    }
    for b in bytes {
        if !is_tchar(*b) {
            return false;
        }
    }
    true
}

/// A byte allowed inside a field value or reason phrase: HTAB, SP, VCHAR or obs-text.
/// Excludes CR, LF, NUL and every other control character, which is what makes injection impossible.
pub(crate) fn is_field_byte(b: u8) -> bool {
    b == b'\t' || (b >= 0x20 && b != 0x7f)
}

/// True when every byte is a field byte.
pub(crate) fn all_field_bytes(bytes: &[u8]) -> bool {
    for b in bytes {
        if !is_field_byte(*b) {
            return false;
        }
    }
    true
}

pub(crate) fn is_ows(b: u8) -> bool {
    b == b' ' || b == b'\t'
}

/// Removes optional whitespace (SP, HTAB) from both ends.
pub(crate) fn trim_ows(bytes: &[u8]) -> &[u8] {
    let mut start = 0usize;
    for b in bytes {
        if !is_ows(*b) {
            break;
        }
        start += 1;
    }
    let mut end = bytes.len();
    while end > start {
        match bytes.get(end - 1) {
            Some(b) if is_ows(*b) => end -= 1,
            _ => break,
        }
    }
    bytes.get(start..end).unwrap_or(EMPTY)
}

/// ASCII case-insensitive equality of two byte strings.
pub(crate) fn eq_ignore_case(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    for (x, y) in a.iter().zip(b.iter()) {
        if lower(*x) != lower(*y) {
            return false;
        }
    }
    true
}

fn lower(b: u8) -> u8 {
    match b {
        b'A'..=b'Z' => b + 32,
        _ => b,
    }
}

/// The value of one hexadecimal digit.
pub(crate) fn hex_value(b: u8) -> Option<u64> {
    match b {
        b'0'..=b'9' => Some(u64::from(b - b'0')),
        b'a'..=b'f' => Some(u64::from(b - b'a') + 10),
        b'A'..=b'F' => Some(u64::from(b - b'A') + 10),
        _ => None,
    }
}

/// Parses a non-empty run of decimal digits with no sign or whitespace. `None` on overflow.
pub(crate) fn parse_decimal(bytes: &[u8]) -> Option<u64> {
    if bytes.is_empty() {
        return None;
    }
    let mut value: u64 = 0;
    for b in bytes {
        let digit = match *b {
            b'0'..=b'9' => u64::from(*b - b'0'),
            _ => return None,
        };
        value = value.checked_mul(10)?.checked_add(digit)?;
    }
    Some(value)
}

/// Appends `bytes` as text, replacing invalid UTF-8 with U+FFFD the way `TextDecoder` does.
pub(crate) fn push_lossy(dst: &mut String, bytes: &[u8]) {
    match std::str::from_utf8(bytes) {
        Ok(text) => dst.push_str(text),
        Err(_) => {
            let owned: String = String::from_utf8_lossy(bytes).into_owned();
            dst.push_str(owned.as_str());
        }
    }
}

/// Quotes untrusted bytes for an error message: escaped, and cut after `MAX_QUOTED` bytes.
pub(crate) fn quote(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len().min(MAX_QUOTED) + 8);
    text.push('"');
    for (index, b) in bytes.iter().enumerate() {
        if index >= MAX_QUOTED {
            text.push_str("...");
            break;
        }
        let b = *b;
        match b {
            b'"' => text.push_str("\\\""),
            b'\\' => text.push_str("\\\\"),
            b'\r' => text.push_str("\\r"),
            b'\n' => text.push_str("\\n"),
            b'\t' => text.push_str("\\t"),
            0x20..=0x7e => text.push(b as char),
            _ => text.push_str(format!("\\x{b:02x}").as_str()),
        }
    }
    text.push('"');
    text
}
