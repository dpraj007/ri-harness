//! JavaScript's `String(number)` for a number that arrived as JSON text.
//!
//! Pi prints tool arguments as JavaScript numbers (`Command timed out after ${timeout} seconds`,
//! `Offset ${offset} is beyond end of file`). JavaScript prints the shortest decimal that reads back
//! as the same double, in plain notation from 1e-6 up to 1e21 and in exponent notation outside. A
//! JSON number with at most 15 significant digits is already that shortest decimal (two different
//! decimals of 15 digits never round to the same double), so its own digits are used, with no float
//! formatting. Longer ones go through `f64`'s `Display`, which is also shortest round-trip.

/// Up to this many significant digits, a decimal is the shortest form of its double.
const EXACT_DIGITS: usize = 15;

/// The decimal digits of a number without leading or trailing zeros, and the position of the decimal
/// point: the value is `0.<digits> * 10^point`.
struct Decimal {
    negative: bool,
    digits: String,
    point: i64,
}

/// `String(value)` for the JSON number `text`, or `None` if `text` is not a number.
/// `as_f64` is the nearest double (`None` when it overflows, which JavaScript prints as Infinity).
pub fn js_number_text(text: &str, as_f64: Option<f64>) -> Option<String> {
    let decimal = parse_decimal(text)?;
    if decimal.digits.is_empty() {
        return Some("0".to_string());
    }
    let Some(value) = as_f64 else {
        let text = if decimal.negative { "-Infinity" } else { "Infinity" };
        return Some(text.to_string());
    };
    if decimal.digits.len() <= EXACT_DIGITS {
        return Some(format_decimal(&decimal));
    }
    let shortest = parse_decimal(format!("{value}").as_str())?;
    if shortest.digits.is_empty() {
        return Some("0".to_string());
    }
    Some(format_decimal(&shortest))
}

/// Reads `-?digits[.digits][e[+-]digits]` (the JSON grammar, also what `f64` `Display` writes).
fn parse_decimal(text: &str) -> Option<Decimal> {
    let (negative, unsigned) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let (mantissa, exponent) = match unsigned.find(['e', 'E']) {
        Some(at) => (unsigned.get(..at)?, parse_exponent(unsigned.get(at + 1..)?)?),
        None => (unsigned, 0i64),
    };
    let (whole, fraction) = match mantissa.find('.') {
        Some(at) => (mantissa.get(..at)?, mantissa.get(at + 1..)?),
        None => (mantissa, ""),
    };
    if whole.is_empty() || !whole.bytes().all(|b: u8| b.is_ascii_digit()) {
        return None;
    }
    if !fraction.bytes().all(|b: u8| b.is_ascii_digit()) {
        return None;
    }
    let mut digits = String::with_capacity(whole.len() + fraction.len());
    digits.push_str(whole);
    digits.push_str(fraction);
    let mut point = (whole.len() as i64).saturating_add(exponent);
    let leading = digits.bytes().take_while(|b: &u8| *b == b'0').count();
    point = point.saturating_sub(leading as i64);
    let significant = digits.get(leading..).unwrap_or("").trim_end_matches('0').to_string();
    Some(Decimal { negative, digits: significant, point })
}

fn parse_exponent(text: &str) -> Option<i64> {
    let (negative, digits) = match text.as_bytes().first() {
        Some(b'-') => (true, text.get(1..)?),
        Some(b'+') => (false, text.get(1..)?),
        _ => (false, text),
    };
    if digits.is_empty() || !digits.bytes().all(|b: u8| b.is_ascii_digit()) {
        return None;
    }
    let mut value: i64 = 0;
    for b in digits.bytes() {
        value = value.saturating_mul(10).saturating_add(i64::from(b - b'0'));
    }
    Some(if negative { -value } else { value })
}

/// ECMAScript's Number::toString(10) layout for `0.<digits> * 10^point`.
fn format_decimal(decimal: &Decimal) -> String {
    let digits = decimal.digits.as_str();
    let k = digits.len() as i64;
    let n = decimal.point;
    let mut out = String::new();
    if decimal.negative {
        out.push('-');
    }
    if k <= n && n <= 21 {
        out.push_str(digits);
        for _ in 0..(n - k) {
            out.push('0');
        }
    } else if 0 < n && n <= 21 {
        out.push_str(digits.get(..n as usize).unwrap_or(digits));
        out.push('.');
        out.push_str(digits.get(n as usize..).unwrap_or(""));
    } else if -6 < n && n <= 0 {
        out.push_str("0.");
        for _ in 0..(-n) {
            out.push('0');
        }
        out.push_str(digits);
    } else {
        let exponent = n - 1;
        out.push_str(digits.get(..1).unwrap_or(digits));
        if k > 1 {
            out.push('.');
            out.push_str(digits.get(1..).unwrap_or(""));
        }
        out.push('e');
        out.push(if exponent < 0 { '-' } else { '+' });
        out.push_str(exponent.unsigned_abs().to_string().as_str());
    }
    out
}
