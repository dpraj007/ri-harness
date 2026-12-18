//! Serialisation, byte-for-byte as JavaScript's `JSON.stringify(v)` and `JSON.stringify(v, null, 2)`.
//!
//! The writer keeps its own stack instead of recursing, so a value built in code (which has no depth limit)
//! cannot overflow the call stack. Numbers are written as their stored text.

use crate::value::Json;

/// The compact form of `value`.
pub fn to_string(value: &Json) -> String {
    let mut out = String::with_capacity(initial_capacity(value));
    write_value(&mut out, value, false);
    out
}

/// The form `JSON.stringify(value, null, 2)` gives: two-space indent, no trailing newline.
pub fn to_string_pretty(value: &Json) -> String {
    let mut out = String::with_capacity(initial_capacity(value));
    write_value(&mut out, value, true);
    out
}

/// Appends the compact form of `value` to `out`.
pub fn write_json(out: &mut String, value: &Json) {
    write_value(out, value, false);
}

/// Appends `s` as a JSON string literal, quotes included.
pub fn write_escaped(out: &mut String, s: &str) {
    out.reserve(s.len() + 2);
    out.push('"');
    let mut run_start = 0;
    for (i, b) in s.bytes().enumerate() {
        if b >= 0x20 && b != b'"' && b != b'\\' {
            continue;
        }
        // `i` is at an ASCII byte, so both slice ends are character boundaries.
        if let Some(run) = s.get(run_start..i) {
            out.push_str(run);
        }
        push_escape(out, b);
        run_start = i + 1;
    }
    if let Some(run) = s.get(run_start..) {
        out.push_str(run);
    }
    out.push('"');
}

fn push_escape(out: &mut String, b: u8) {
    match b {
        b'"' => out.push_str("\\\""),
        b'\\' => out.push_str("\\\\"),
        0x08 => out.push_str("\\b"),
        0x0C => out.push_str("\\f"),
        b'\n' => out.push_str("\\n"),
        b'\r' => out.push_str("\\r"),
        b'\t' => out.push_str("\\t"),
        _ => {
            out.push_str("\\u00");
            out.push(hex_digit(b >> 4));
            out.push(hex_digit(b & 0x0F));
        }
    }
}

fn hex_digit(nibble: u8) -> char {
    if nibble < 10 {
        (b'0' + nibble) as char
    } else {
        (b'a' + nibble - 10) as char
    }
}

/// A cheap guess that avoids the first few reallocations for scalars and small containers.
fn initial_capacity(value: &Json) -> usize {
    match value {
        Json::String(text) => text.len() + 2,
        Json::Number(text) => text.len(),
        Json::Array(items) => 2 + items.len() * 8,
        Json::Object(members) => 2 + members.len() * 16,
        Json::Null | Json::Bool(_) => 5,
    }
}

/// An open array or object and the index of its next element.
#[derive(Clone, Copy)]
enum Frame<'a> {
    Array(&'a [Json], usize),
    Object(&'a [(String, Json)], usize),
}

fn write_value(out: &mut String, root: &Json, pretty: bool) {
    let mut stack: Vec<Frame<'_>> = Vec::new();
    let mut next: Option<&Json> = Some(root);
    loop {
        if let Some(value) = next.take() {
            open_value(out, value, &mut stack);
        }
        let depth = stack.len();
        match stack.pop() {
            None => return,
            Some(Frame::Array(items, index)) => match items.get(index) {
                Some(item) => {
                    separate(out, index, pretty, depth);
                    stack.push(Frame::Array(items, index + 1));
                    next = Some(item);
                }
                None => close(out, ']', pretty, depth - 1),
            },
            Some(Frame::Object(members, index)) => match members.get(index) {
                Some((key, value)) => {
                    separate(out, index, pretty, depth);
                    write_escaped(out, key.as_str());
                    out.push_str(if pretty { ": " } else { ":" });
                    stack.push(Frame::Object(members, index + 1));
                    next = Some(value);
                }
                None => close(out, '}', pretty, depth - 1),
            },
        }
    }
}

/// Writes a scalar, an empty container, or the opening bracket of a container (pushed on `stack`).
fn open_value<'a>(out: &mut String, value: &'a Json, stack: &mut Vec<Frame<'a>>) {
    match value {
        Json::Null => out.push_str("null"),
        Json::Bool(true) => out.push_str("true"),
        Json::Bool(false) => out.push_str("false"),
        Json::Number(text) => out.push_str(text.as_str()),
        Json::String(text) => write_escaped(out, text.as_str()),
        Json::Array(items) if items.is_empty() => out.push_str("[]"),
        Json::Object(members) if members.is_empty() => out.push_str("{}"),
        Json::Array(items) => {
            out.push('[');
            stack.push(Frame::Array(items.as_slice(), 0));
        }
        Json::Object(members) => {
            out.push('{');
            stack.push(Frame::Object(members.as_slice(), 0));
        }
    }
}

/// Before element `index` of a container at nesting `depth` (1 for the outermost).
fn separate(out: &mut String, index: usize, pretty: bool, depth: usize) {
    if index > 0 {
        out.push(',');
    }
    if pretty {
        newline_indent(out, depth);
    }
}

fn close(out: &mut String, bracket: char, pretty: bool, depth: usize) {
    if pretty {
        newline_indent(out, depth);
    }
    out.push(bracket);
}

fn newline_indent(out: &mut String, depth: usize) {
    out.push('\n');
    for _ in 0..depth {
        out.push_str("  ");
    }
}
