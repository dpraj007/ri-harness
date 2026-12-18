//! The message V8's `JSON.parse` (Node 22, V8 12.4) throws for malformed text.
//!
//! Pi shows these messages to the model: a malformed tool call gets
//! `Invalid arguments for tool "x": <V8 message>\n\nReceived arguments:\n<text>`. The scanner below
//! retraces V8's `JsonParser` far enough to find the first error, its message template and its
//! position. Positions count UTF-16 code units, as V8's do. Ported from V8's `json-parser.cc` from
//! memory of its structure; the templates are V8's `messages.h` texts. Two points are not certain and
//! are documented as such: the exact wording of the unterminated-fraction message, and whether a
//! source of exactly 21 units still counts as short for the context snippet.
//!
//! The scanner keeps its own stack instead of recursing, so no input can overflow the call stack.

const MAX_CONTEXT: usize = 10;
const MIN_LENGTH_FOR_CONTEXT: usize = MAX_CONTEXT * 2 + 1;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Token {
    Str,
    Num,
    LBrace,
    LBrack,
    Literal,
    Colon,
    Comma,
    RBrack,
    RBrace,
    Illegal,
    Eos,
}

/// The V8 message for `text`, or `None` if V8 would accept it.
pub fn v8_parse_error(text: &str) -> Option<String> {
    let units = to_utf16(text);
    let mut scan = Scan {
        units: units.as_slice(),
        pos: 0,
    };
    scan.document().err()
}

struct Scan<'a> {
    units: &'a [u16],
    pos: usize,
}

#[derive(Clone, Copy)]
enum Frame {
    Array,
    Object,
}

type Scanned = Result<(), String>;

impl Scan<'_> {
    fn unit(&self, at: usize) -> Option<u16> {
        self.units.get(at).copied()
    }

    fn skip_whitespace(&mut self) {
        while let Some(u) = self.unit(self.pos) {
            if u == 0x20 || u == 0x09 || u == 0x0A || u == 0x0D {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn token_of(unit: Option<u16>) -> Token {
        match unit {
            None => Token::Eos,
            Some(u) => match u {
                0x22 => Token::Str,
                0x2D | 0x30..=0x39 => Token::Num,
                0x7B => Token::LBrace,
                0x5B => Token::LBrack,
                0x74 | 0x66 | 0x6E => Token::Literal,
                0x3A => Token::Colon,
                0x2C => Token::Comma,
                0x5D => Token::RBrack,
                0x7D => Token::RBrace,
                _ => Token::Illegal,
            },
        }
    }

    fn peek(&self) -> Token {
        Scan::token_of(self.unit(self.pos))
    }

    fn document(&mut self) -> Scanned {
        let mut stack: Vec<Frame> = Vec::new();
        self.skip_whitespace();
        self.value(&mut stack)?;
        loop {
            let Some(frame) = stack.last().copied() else {
                break;
            };
            self.skip_whitespace();
            if self.peek() == Token::Comma {
                self.pos += 1;
                if let Frame::Object = frame {
                    self.expect(Token::Str, "Expected double-quoted property name")?;
                    self.string()?;
                    self.expect(Token::Colon, "Expected ':' after property name")?;
                }
                self.skip_whitespace();
                self.value(&mut stack)?;
                continue;
            }
            match frame {
                Frame::Array => {
                    self.expect(Token::RBrack, "Expected ',' or ']' after array element")?
                }
                Frame::Object => {
                    self.expect(Token::RBrace, "Expected ',' or '}' after property value")?
                }
            }
            stack.pop();
        }
        self.skip_whitespace();
        if self.peek() != Token::Eos {
            return Err(self.at_position("Unexpected non-whitespace character after JSON"));
        }
        Ok(())
    }

    /// Scans one value at the cursor (whitespace already skipped). An array or object that is not empty
    /// is opened (its first member scanned up to its value) and pushed on `stack`.
    fn value(&mut self, stack: &mut Vec<Frame>) -> Scanned {
        match self.peek() {
            Token::Str => {
                self.pos += 1;
                self.string()
            }
            Token::Num => self.number(),
            Token::Literal => self.literal(),
            Token::LBrack => {
                self.pos += 1;
                self.skip_whitespace();
                if self.peek() == Token::RBrack {
                    self.pos += 1;
                    return Ok(());
                }
                stack.push(Frame::Array);
                self.value(stack)
            }
            Token::LBrace => {
                self.pos += 1;
                self.skip_whitespace();
                if self.peek() == Token::RBrace {
                    self.pos += 1;
                    return Ok(());
                }
                self.expect(Token::Str, "Expected property name or '}'")?;
                self.string()?;
                self.expect(Token::Colon, "Expected ':' after property name")?;
                stack.push(Frame::Object);
                self.skip_whitespace();
                self.value(stack)
            }
            token => Err(self.unexpected(token)),
        }
    }

    /// V8's `ExpectNext`: skip whitespace, then the token must be `token` (which is consumed).
    fn expect(&mut self, token: Token, message: &str) -> Scanned {
        self.skip_whitespace();
        if self.peek() == token {
            self.pos += 1;
            Ok(())
        } else {
            Err(self.positioned(message))
        }
    }

    /// The rest of a string after its opening quote.
    fn string(&mut self) -> Scanned {
        loop {
            let Some(u) = self.unit(self.pos) else {
                return Err(self.positioned("Unterminated string"));
            };
            match u {
                0x22 => {
                    self.pos += 1;
                    return Ok(());
                }
                0x5C => {
                    self.pos += 1;
                    self.escape()?;
                }
                0x00..=0x1F => {
                    return Err(self.positioned("Bad control character in string literal"));
                }
                _ => self.pos += 1,
            }
        }
    }

    /// An escape, with the cursor on the character after the backslash.
    fn escape(&mut self) -> Scanned {
        let Some(u) = self.unit(self.pos) else {
            return Err(self.unexpected(Token::Eos));
        };
        if u > 0xFF {
            return Err(self.unexpected(Token::Illegal));
        }
        match u {
            0x22 | 0x5C | 0x2F | 0x62 | 0x66 | 0x6E | 0x72 | 0x74 => {
                self.pos += 1;
                Ok(())
            }
            0x75 => {
                for _ in 0..4 {
                    self.pos += 1;
                    let hex = self.unit(self.pos).map(is_hex).unwrap_or(false);
                    if !hex {
                        return Err(self.positioned("Bad Unicode escape"));
                    }
                }
                self.pos += 1;
                Ok(())
            }
            _ => Err(self.positioned("Bad escaped character")),
        }
    }

    fn number(&mut self) -> Scanned {
        if self.unit(self.pos) == Some(0x2D) {
            self.pos += 1;
        }
        match self.unit(self.pos) {
            Some(0x30) => {
                self.pos += 1;
                if self.unit(self.pos).map(is_digit).unwrap_or(false) {
                    return Err(self.unexpected(Token::Num));
                }
            }
            Some(u) if is_digit(u) => self.digits(),
            _ => return Err(self.positioned("No number after minus sign")),
        }
        if self.unit(self.pos) == Some(0x2E) {
            self.pos += 1;
            if !self.unit(self.pos).map(is_digit).unwrap_or(false) {
                return Err(self.positioned("Unterminated fractional number"));
            }
            self.digits();
        }
        if matches!(self.unit(self.pos), Some(0x65 | 0x45)) {
            self.pos += 1;
            if matches!(self.unit(self.pos), Some(0x2B | 0x2D)) {
                self.pos += 1;
            }
            if !self.unit(self.pos).map(is_digit).unwrap_or(false) {
                return Err(self.positioned("Exponent part is missing a number"));
            }
            self.digits();
        }
        Ok(())
    }

    fn digits(&mut self) {
        while self.unit(self.pos).map(is_digit).unwrap_or(false) {
            self.pos += 1;
        }
    }

    /// `true`, `false` or `null`, compared one unit at a time as V8's `ScanLiteral` does.
    fn literal(&mut self) -> Scanned {
        let word: &[u8] = match self.unit(self.pos) {
            Some(0x74) => b"true",
            Some(0x66) => b"false",
            _ => b"null",
        };
        self.pos += 1;
        for expected in word.iter().skip(1) {
            match self.unit(self.pos) {
                None => return Err(self.unexpected(Token::Eos)),
                Some(u) if u == *expected as u16 => self.pos += 1,
                Some(u) => return Err(self.unexpected(Scan::token_of(Some(u)))),
            }
        }
        Ok(())
    }

    /// A message from a template that ends in a position, as `<message> in JSON at position N (line L column C)`.
    fn positioned(&self, message: &str) -> String {
        self.at_position(format!("{message} in JSON").as_str())
    }

    /// `<message> at position N (line L column C)`; the one template without "in JSON" is V8's
    /// `kJsonParseUnexpectedNonWhiteSpaceCharacter`.
    fn at_position(&self, message: &str) -> String {
        let (line, column) = self.line_column();
        format!(
            "{message} at position {} (line {line} column {column})",
            self.pos
        )
    }

    /// V8's `CalculateFileLocation`: CR, LF and CRLF each end a line.
    fn line_column(&self) -> (usize, usize) {
        let mut line = 1usize;
        let mut line_start = 0usize;
        let mut i = 0usize;
        while i < self.pos {
            let u = self.unit(i).unwrap_or(0);
            if u == 0x0D && i + 1 < self.pos && self.unit(i + 1) == Some(0x0A) {
                i += 1;
            }
            if u == 0x0D || u == 0x0A {
                line += 1;
                line_start = i + 1;
            }
            i += 1;
        }
        (line, 1 + self.pos - line_start.min(self.pos))
    }

    /// V8's `LookUpErrorMessageForJsonToken`: the message for an unexpected token with no template of its own.
    fn unexpected(&self, token: Token) -> String {
        match token {
            Token::Eos => String::from("Unexpected end of JSON input"),
            Token::Num => self.positioned("Unexpected number"),
            Token::Str => self.positioned("Unexpected string"),
            _ => self.unexpected_character(),
        }
    }

    fn unexpected_character(&self) -> String {
        let source = from_utf16(self.units);
        if matches!(
            source.as_str(),
            "NaN" | "Infinity" | "undefined" | "[object Object]"
        ) {
            return format!("\"{source}\" is not valid JSON");
        }
        let pos = self.pos;
        let character = from_utf16(self.units.get(pos..pos + 1).unwrap_or(&[]));
        let length = self.units.len();
        if length < MIN_LENGTH_FOR_CONTEXT {
            return format!("Unexpected token '{character}', \"{source}\" is not valid JSON");
        }
        let (start, end, before, after) = if pos < MAX_CONTEXT {
            (0, pos + MAX_CONTEXT, "", "...")
        } else if pos < length - MAX_CONTEXT {
            (pos - MAX_CONTEXT, pos + MAX_CONTEXT, "...", "...")
        } else {
            (pos - MAX_CONTEXT, length, "...", "")
        };
        let context = from_utf16(self.units.get(start..end.min(length)).unwrap_or(&[]));
        format!("Unexpected token '{character}', {before}\"{context}\"{after} is not valid JSON")
    }
}

fn is_digit(u: u16) -> bool {
    (0x30..=0x39).contains(&u)
}

fn is_hex(u: u16) -> bool {
    is_digit(u) || (0x41..=0x46).contains(&u) || (0x61..=0x66).contains(&u)
}

/// UTF-16 code units of `text`.
pub fn to_utf16(text: &str) -> Vec<u16> {
    let mut units: Vec<u16> = Vec::with_capacity(text.len());
    for c in text.chars() {
        let code = c as u32;
        if code >= 0x10000 {
            let offset = code - 0x10000;
            units.push((0xD800 + (offset >> 10)) as u16);
            units.push((0xDC00 + (offset & 0x3FF)) as u16);
        } else {
            units.push(code as u16);
        }
    }
    units
}

/// Text from UTF-16 code units; a lone surrogate becomes U+FFFD, as it does when Node writes it out.
pub fn from_utf16(units: &[u16]) -> String {
    let mut out = String::with_capacity(units.len());
    let mut i = 0usize;
    while let Some(u) = units.get(i).copied() {
        i += 1;
        let code: u32 = if (0xD800..0xDC00).contains(&u) {
            match units.get(i).copied() {
                Some(low) if (0xDC00..0xE000).contains(&low) => {
                    i += 1;
                    0x10000 + (((u as u32) - 0xD800) << 10) + ((low as u32) - 0xDC00)
                }
                _ => 0xFFFD,
            }
        } else if (0xDC00..0xE000).contains(&u) {
            0xFFFD
        } else {
            u as u32
        };
        out.push(char::from_u32(code).unwrap_or('\u{FFFD}'));
    }
    out
}
