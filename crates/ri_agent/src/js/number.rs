//! JavaScript number semantics where they reach the model or the output: `String(n)` /
//! `JSON.stringify(n)` formatting and `Number(string)` conversion.
//!
//! Pi parses JSON with `JSON.parse`, so every number becomes an IEEE double and is written back in
//! JavaScript's shortest form (`1.0` becomes `1`, `1e3` becomes `1000`, a value too large for a double
//! becomes `null`). Ri keeps numbers as text, so these helpers reproduce that rewriting.

/// `Number::toString(x)` from ECMA-262 (radix 10), e.g. `1e21`, `1.5e-7`, `123.45`.
pub fn format_js_number(value: f64) -> String {
    if value.is_nan() {
        return String::from("NaN");
    }
    if value.is_infinite() {
        return String::from(if value > 0.0 { "Infinity" } else { "-Infinity" });
    }
    if value == 0.0 {
        return String::from("0");
    }
    let (digits, point) = shortest_digits(value.abs());
    let mut out = String::new();
    if value < 0.0 {
        out.push('-');
    }
    write_digits(&mut out, digits.as_str(), point);
    out
}

/// The shortest round-trip digits of a positive finite `value` and the position `n` of the decimal
/// point, so that value = 0.digits × 10^n (ECMA-262's `s` and `n`, with `k` = digits.len()).
fn shortest_digits(value: f64) -> (String, i64) {
    // Rust's `Display` for f64 prints the shortest round-trip digits in plain decimal notation.
    let text = format!("{value}");
    let (int_part, frac_part) = match text.split_once('.') {
        Some((int_part, frac_part)) => (int_part, frac_part),
        None => (text.as_str(), ""),
    };
    let mut all = String::with_capacity(int_part.len() + frac_part.len());
    all.push_str(int_part);
    all.push_str(frac_part);
    let leading = all.bytes().take_while(|b: &u8| *b == b'0').count();
    let significant = all.get(leading..).unwrap_or("");
    let trimmed = significant.trim_end_matches('0');
    let point = int_part.len() as i64 - leading as i64;
    (trimmed.to_string(), point)
}

fn write_digits(out: &mut String, digits: &str, n: i64) {
    let k = digits.len() as i64;
    if k <= n && n <= 21 {
        out.push_str(digits);
        for _ in 0..(n - k) {
            out.push('0');
        }
    } else if 0 < n && n <= 21 {
        let split = n as usize;
        out.push_str(digits.get(..split).unwrap_or(""));
        out.push('.');
        out.push_str(digits.get(split..).unwrap_or(""));
    } else if -6 < n && n <= 0 {
        out.push_str("0.");
        for _ in 0..(-n) {
            out.push('0');
        }
        out.push_str(digits);
    } else {
        let exponent = n - 1;
        out.push_str(digits.get(..1).unwrap_or(""));
        if k > 1 {
            out.push('.');
            out.push_str(digits.get(1..).unwrap_or(""));
        }
        out.push('e');
        out.push(if exponent < 0 { '-' } else { '+' });
        out.push_str(exponent.abs().to_string().as_str());
    }
}

/// The JSON text JavaScript writes for the number whose JSON source is `text`: `None` when the value
/// overflows a double (JavaScript then has `Infinity`, which `JSON.stringify` writes as `null`).
pub fn normalize_json_number(text: &str) -> Option<String> {
    let value = parse_decimal(text)?;
    if value.is_finite() {
        Some(format_js_number(value))
    } else {
        None
    }
}

/// `Number(text)`: `None` for NaN. May return an infinity.
pub fn js_to_number(text: &str) -> Option<f64> {
    let trimmed = trim_js_whitespace(text);
    if trimmed.is_empty() {
        return Some(0.0);
    }
    match trimmed {
        "Infinity" | "+Infinity" => return Some(f64::INFINITY),
        "-Infinity" => return Some(f64::NEG_INFINITY),
        _ => {}
    }
    let prefix: String = trimmed.get(..2).unwrap_or("").to_ascii_lowercase();
    let radix = match prefix.as_str() {
        "0x" => 16,
        "0o" => 8,
        "0b" => 2,
        _ => 10,
    };
    if radix != 10 {
        return parse_radix(trimmed.get(2..).unwrap_or(""), radix);
    }
    if !is_decimal_literal(trimmed) {
        return None;
    }
    parse_decimal(trimmed)
}

fn parse_decimal(text: &str) -> Option<f64> {
    let value: Result<f64, _> = text.parse::<f64>();
    value.ok()
}

fn parse_radix(digits: &str, radix: u32) -> Option<f64> {
    if digits.is_empty() {
        return None;
    }
    let mut exact: u128 = 0;
    let mut approx: f64 = 0.0;
    let mut overflowed = false;
    for c in digits.chars() {
        let digit = c.to_digit(radix)?;
        if !overflowed {
            match exact
                .checked_mul(radix as u128)
                .and_then(|v: u128| v.checked_add(digit as u128))
            {
                Some(next) => exact = next,
                None => {
                    overflowed = true;
                    approx = exact as f64;
                }
            }
        }
        if overflowed {
            approx = approx * radix as f64 + digit as f64;
        }
    }
    Some(if overflowed { approx } else { exact as f64 })
}

/// ECMA-262 `StrDecimalLiteral` without `Infinity`: sign, digits with an optional fraction (either side
/// may be empty but not both), optional exponent with at least one digit.
fn is_decimal_literal(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut i = 0usize;
    if matches!(bytes.first(), Some(b'+' | b'-')) {
        i = 1;
    }
    let int_digits = count_digits(bytes, i);
    i += int_digits;
    let mut frac_digits = 0usize;
    let at_dot: Option<&u8> = bytes.get(i);
    if at_dot == Some(&b'.') {
        i += 1;
        frac_digits = count_digits(bytes, i);
        i += frac_digits;
    }
    if int_digits == 0 && frac_digits == 0 {
        return false;
    }
    if matches!(bytes.get(i), Some(b'e' | b'E')) {
        i += 1;
        if matches!(bytes.get(i), Some(b'+' | b'-')) {
            i += 1;
        }
        let exp_digits = count_digits(bytes, i);
        if exp_digits == 0 {
            return false;
        }
        i += exp_digits;
    }
    i == bytes.len()
}

fn count_digits(bytes: &[u8], from: usize) -> usize {
    let mut n = 0usize;
    while let Some(b) = bytes.get(from + n) {
        if !b.is_ascii_digit() {
            break;
        }
        n += 1;
    }
    n
}

/// JavaScript's `WhiteSpace` and `LineTerminator` characters, as `String.prototype.trim` removes them.
pub fn is_js_whitespace(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{0B}' | '\u{0C}' | '\r' | ' ' | '\u{A0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200A}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202F}'
                | '\u{205F}'
                | '\u{3000}'
                | '\u{FEFF}'
    )
}

/// `String.prototype.trim`.
pub fn trim_js_whitespace(text: &str) -> &str {
    text.trim_matches(|c: char| is_js_whitespace(c))
}
