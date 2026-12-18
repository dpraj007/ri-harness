//! Helpers shared by the checks: comparisons that report expected and actual values, and the FNV-1a
//! hash the reference tables use for long outputs.

/// FNV-1a, 64-bit, over the UTF-8 bytes of `text`.
pub fn fnv1a64(text: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.bytes() {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// At most `max` bytes of `text` around byte `at`, cut on character boundaries, with escapes.
fn excerpt(text: &str, at: usize, max: usize) -> String {
    let mut start = at.saturating_sub(max / 2).min(text.len());
    while start > 0 && !text.is_char_boundary(start) {
        start -= 1;
    }
    let mut end = start.saturating_add(max).min(text.len());
    while end < text.len() && !text.is_char_boundary(end) {
        end += 1;
    }
    let piece = text.get(start..end).unwrap_or("");
    format!("[{start}..{end}] \"{}\"", escape(piece))
}

/// Printable ASCII as is, everything else escaped, so differences in whitespace show.
pub fn escape(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            ' '..='~' => out.push(c),
            _ => out.push_str(&format!("\\u{{{:x}}}", c as u32)),
        }
    }
    out
}

/// Compares two strings; on a mismatch reports both lengths, the first differing byte and the text
/// around it.
pub fn same_text(label: &str, expected: &str, actual: &str) -> Result<(), String> {
    if expected == actual {
        return Ok(());
    }
    let e = expected.as_bytes();
    let a = actual.as_bytes();
    let mut at: usize = 0;
    while at < e.len() && at < a.len() && e.get(at) == a.get(at) {
        at += 1;
    }
    Err(format!(
        "{label}: texts differ at byte {at} (expected {} bytes, actual {} bytes)\n  expected {}\n  actual   {}",
        e.len(),
        a.len(),
        excerpt(expected, at, 160),
        excerpt(actual, at, 160),
    ))
}

/// Compares two numbers.
pub fn same_usize(label: &str, expected: usize, actual: usize) -> Result<(), String> {
    if expected == actual {
        Ok(())
    } else {
        Err(format!("{label}: expected {expected}, actual {actual}"))
    }
}

/// Compares two flags.
pub fn same_bool(label: &str, expected: bool, actual: bool) -> Result<(), String> {
    if expected == actual {
        Ok(())
    } else {
        Err(format!("{label}: expected {expected}, actual {actual}"))
    }
}

/// `"lines"`, `"bytes"` or `"null"`, as Pi stores `truncatedBy`.
pub fn by_name(by: Option<crate::truncate::TruncatedBy>) -> &'static str {
    match by {
        Some(value) => value.as_str(),
        None => "null",
    }
}

/// Lines `make(0)..make(count - 1)` joined with "\n", like the Pi tests' `lines` helper.
pub fn join_lines(count: usize, make: &dyn Fn(usize) -> String) -> String {
    let mut text = String::new();
    for i in 0..count {
        if i > 0 {
            text.push('\n');
        }
        text.push_str(make(i).as_str());
    }
    text
}
