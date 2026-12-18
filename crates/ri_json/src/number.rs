//! JSON number grammar and conversions from number text.
//!
//! Numbers are kept as text, so conversions work on the digits directly: an exact integer test needs no
//! float rounding, and a huge exponent such as "1e400" or "0e99999999999" costs nothing.

/// Scans one number starting at `start`. Returns the end offset, or the offset of the first byte that
/// breaks the grammar `-? (0 | [1-9][0-9]*) (. [0-9]+)? ([eE] [+-]? [0-9]+)?`.
pub(crate) fn scan(input: &[u8], start: usize) -> Result<usize, usize> {
    let mut i = start;
    if byte_at(input, i) == Some(b'-') {
        i += 1;
    }
    match byte_at(input, i) {
        Some(b'0') => i += 1,
        Some(b'1'..=b'9') => i = skip_digits(input, i + 1),
        _ => return Err(i),
    }
    if byte_at(input, i) == Some(b'.') {
        i += 1;
        if !is_digit(byte_at(input, i)) {
            return Err(i);
        }
        i = skip_digits(input, i);
    }
    if matches!(byte_at(input, i), Some(b'e') | Some(b'E')) {
        i += 1;
        if matches!(byte_at(input, i), Some(b'+') | Some(b'-')) {
            i += 1;
        }
        if !is_digit(byte_at(input, i)) {
            return Err(i);
        }
        i = skip_digits(input, i);
    }
    Ok(i)
}

/// True if `text` is exactly one JSON number.
pub(crate) fn is_valid(text: &[u8]) -> bool {
    scan(text, 0) == Ok(text.len())
}

pub(crate) fn to_i64(text: &str) -> Option<i64> {
    let (negative, magnitude) = integral(text)?;
    if !negative {
        return if magnitude <= i64::MAX as u64 {
            Some(magnitude as i64)
        } else {
            None
        };
    }
    if magnitude <= i64::MAX as u64 {
        Some(-(magnitude as i64))
    } else if magnitude == i64::MAX as u64 + 1 {
        Some(i64::MIN)
    } else {
        None
    }
}

pub(crate) fn to_u64(text: &str) -> Option<u64> {
    let (negative, magnitude) = integral(text)?;
    if negative && magnitude != 0 {
        None
    } else {
        Some(magnitude)
    }
}

pub(crate) fn to_f64(text: &str) -> Option<f64> {
    let value: f64 = text.parse::<f64>().ok()?;
    if value.is_finite() { Some(value) } else { None }
}

fn byte_at(input: &[u8], i: usize) -> Option<u8> {
    input.get(i).copied()
}

fn is_digit(b: Option<u8>) -> bool {
    matches!(b, Some(b'0'..=b'9'))
}

fn skip_digits(input: &[u8], start: usize) -> usize {
    let mut i = start;
    while is_digit(byte_at(input, i)) {
        i += 1;
    }
    i
}

/// The parts of a number: its sign, its integer and fraction digits, and its exponent.
struct Parts<'a> {
    negative: bool,
    int_digits: &'a [u8],
    frac_digits: &'a [u8],
    exponent: i64,
}

/// Splits number text that `scan` accepted. Returns `None` for anything else.
fn split(text: &str) -> Option<Parts<'_>> {
    let bytes = text.as_bytes();
    if !is_valid(bytes) {
        return None;
    }
    let negative = byte_at(bytes, 0) == Some(b'-');
    let int_start = if negative { 1 } else { 0 };
    let int_end = skip_digits(bytes, int_start);
    let mut frac_start = int_end;
    let mut frac_end = int_end;
    if byte_at(bytes, int_end) == Some(b'.') {
        frac_start = int_end + 1;
        frac_end = skip_digits(bytes, frac_start);
    }
    let exponent = parse_exponent(bytes, frac_end);
    Some(Parts {
        negative,
        int_digits: bytes.get(int_start..int_end)?,
        frac_digits: bytes.get(frac_start..frac_end)?,
        exponent,
    })
}

/// Reads the exponent after an `e`/`E` at `at`, saturating: any exponent past `i64` range is far beyond
/// what an integer conversion could use.
fn parse_exponent(bytes: &[u8], at: usize) -> i64 {
    if !matches!(byte_at(bytes, at), Some(b'e') | Some(b'E')) {
        return 0;
    }
    let mut i = at + 1;
    let negative = byte_at(bytes, i) == Some(b'-');
    if matches!(byte_at(bytes, i), Some(b'+') | Some(b'-')) {
        i += 1;
    }
    let mut value: i64 = 0;
    while let Some(b) = byte_at(bytes, i) {
        if !b.is_ascii_digit() {
            break;
        }
        value = value.saturating_mul(10).saturating_add(i64::from(b - b'0'));
        i += 1;
    }
    if negative { -value } else { value }
}

/// The digit at position `k` of the integer digits followed by the fraction digits.
fn digit(parts: &Parts<'_>, k: usize) -> u8 {
    let int_len = parts.int_digits.len();
    let b = if k < int_len {
        byte_at(parts.int_digits, k)
    } else {
        byte_at(parts.frac_digits, k - int_len)
    };
    b.unwrap_or(b'0').wrapping_sub(b'0')
}

/// Sign and magnitude of an exactly integral number whose magnitude fits a `u64`; `None` otherwise.
fn integral(text: &str) -> Option<(bool, u64)> {
    let parts = split(text)?;
    let total = parts.int_digits.len() + parts.frac_digits.len();
    let mut first = 0;
    while first < total && digit(&parts, first) == 0 {
        first += 1;
    }
    if first == total {
        return Some((parts.negative, 0));
    }
    let mut last = total - 1;
    while last > first && digit(&parts, last) == 0 {
        last -= 1;
    }
    // value = digits[first..=last] * 10^scale
    let trailing_zeros = (total - 1 - last) as i64;
    let scale = parts
        .exponent
        .saturating_sub(parts.frac_digits.len() as i64)
        .saturating_add(trailing_zeros);
    let significant = (last - first + 1) as i64;
    if scale < 0 || significant.saturating_add(scale) > 20 {
        return None;
    }
    let mut magnitude: u64 = 0;
    for k in first..=last {
        magnitude = magnitude
            .checked_mul(10)?
            .checked_add(u64::from(digit(&parts, k)))?;
    }
    for _ in 0..scale {
        magnitude = magnitude.checked_mul(10)?;
    }
    Some((parts.negative, magnitude))
}
