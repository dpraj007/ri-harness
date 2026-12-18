//! Strict RFC 8259 parser.
//!
//! One recursive descent over the bytes at a single concrete type, with an explicit depth limit: a stack
//! overflow under Rattle is a silent SIGTRAP, so nesting past `MAX_DEPTH` is an ordinary error. Every byte
//! read goes through `get`, so no input can make the parser panic.

use crate::error::JsonError;
use crate::number;
use crate::object::merge_duplicate_keys;
use crate::string::read_string;
use crate::value::Json;

/// The deepest nesting of arrays and objects that `parse` accepts.
pub const MAX_DEPTH: usize = 256;

const BOM: &[u8] = b"\xEF\xBB\xBF";

/// Parses exactly one JSON value, optionally surrounded by whitespace.
pub fn parse(input: &[u8]) -> Result<Json, JsonError> {
    let head: Option<&[u8]> = input.get(0..3);
    if head == Some(BOM) {
        return Err(JsonError::new("byte order mark is not allowed", 0));
    }
    let mut parser = Parser { input, pos: 0 };
    parser.skip_whitespace();
    let value = parser.parse_value(0)?;
    parser.skip_whitespace();
    if parser.pos < input.len() {
        return Err(JsonError::new(
            "unexpected characters after the value",
            parser.pos,
        ));
    }
    Ok(value)
}

/// `parse` for text that is already a `str`.
pub fn parse_str(input: &str) -> Result<Json, JsonError> {
    parse(input.as_bytes())
}

struct Parser<'a> {
    input: &'a [u8],
    pos: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<u8> {
        self.input.get(self.pos).copied()
    }

    fn skip_whitespace(&mut self) {
        while let Some(b' ' | b'\t' | b'\n' | b'\r') = self.peek() {
            self.pos += 1;
        }
    }

    fn end_of_input(&self) -> JsonError {
        JsonError::new("unexpected end of input", self.pos)
    }

    /// Parses the value at `pos`. `depth` is the number of arrays and objects already open around it.
    fn parse_value(&mut self, depth: usize) -> Result<Json, JsonError> {
        match self.peek() {
            None => Err(self.end_of_input()),
            Some(b'[') => self.parse_array(depth + 1),
            Some(b'{') => self.parse_object(depth + 1),
            Some(b'"') => {
                let (text, end) = read_string(self.input, self.pos)?;
                self.pos = end;
                Ok(Json::String(text))
            }
            Some(b't') => self.parse_literal(b"true", Json::Bool(true)),
            Some(b'f') => self.parse_literal(b"false", Json::Bool(false)),
            Some(b'n') => self.parse_literal(b"null", Json::Null),
            Some(b'-' | b'0'..=b'9') => self.parse_number(),
            Some(_) => Err(JsonError::new("expected a value", self.pos)),
        }
    }

    fn parse_literal(&mut self, word: &[u8], value: Json) -> Result<Json, JsonError> {
        let end = self.pos.saturating_add(word.len());
        let found: Option<&[u8]> = self.input.get(self.pos..end);
        if found != Some(word) {
            return Err(JsonError::new("invalid literal", self.pos));
        }
        self.pos = end;
        Ok(value)
    }

    fn parse_number(&mut self) -> Result<Json, JsonError> {
        let start = self.pos;
        let end = match number::scan(self.input, start) {
            Ok(end) => end,
            Err(at) => return Err(JsonError::new("invalid number", at)),
        };
        let text = self
            .input
            .get(start..end)
            .and_then(|b: &[u8]| std::str::from_utf8(b).ok());
        let Some(text) = text else {
            return Err(JsonError::new("invalid number", start));
        };
        self.pos = end;
        Ok(Json::Number(text.to_string()))
    }

    fn check_depth(&self, depth: usize) -> Result<(), JsonError> {
        if depth > MAX_DEPTH {
            let limit: usize = MAX_DEPTH;
            return Err(JsonError {
                message: format!("nesting deeper than {limit} levels"),
                offset: self.pos,
            });
        }
        Ok(())
    }

    fn parse_array(&mut self, depth: usize) -> Result<Json, JsonError> {
        self.check_depth(depth)?;
        self.pos += 1;
        let mut items: Vec<Json> = Vec::new();
        self.skip_whitespace();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(Json::Array(items));
        }
        loop {
            self.skip_whitespace();
            items.push(self.parse_value(depth)?);
            self.skip_whitespace();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(Json::Array(items));
                }
                None => return Err(self.end_of_input()),
                Some(_) => return Err(JsonError::new("expected ',' or ']'", self.pos)),
            }
        }
    }

    fn parse_object(&mut self, depth: usize) -> Result<Json, JsonError> {
        self.check_depth(depth)?;
        self.pos += 1;
        let mut members: Vec<(String, Json)> = Vec::new();
        self.skip_whitespace();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(Json::Object(members));
        }
        loop {
            self.skip_whitespace();
            members.push(self.parse_member(depth)?);
            self.skip_whitespace();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(Json::Object(merge_duplicate_keys(members)));
                }
                None => return Err(self.end_of_input()),
                Some(_) => return Err(JsonError::new("expected ',' or '}'", self.pos)),
            }
        }
    }

    fn parse_member(&mut self, depth: usize) -> Result<(String, Json), JsonError> {
        match self.peek() {
            Some(b'"') => {}
            None => return Err(self.end_of_input()),
            Some(_) => return Err(JsonError::new("expected a string key", self.pos)),
        }
        let (key, end) = read_string(self.input, self.pos)?;
        self.pos = end;
        self.skip_whitespace();
        match self.peek() {
            Some(b':') => self.pos += 1,
            None => return Err(self.end_of_input()),
            Some(_) => return Err(JsonError::new("expected ':'", self.pos)),
        }
        self.skip_whitespace();
        let value = self.parse_value(depth)?;
        Ok((key, value))
    }
}
