//! The parse error type.

use std::fmt;

/// Why parsing failed, and the byte offset in the input where it was noticed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsonError {
    pub message: String,
    pub offset: usize,
}

impl JsonError {
    pub fn new(message: &str, offset: usize) -> JsonError {
        JsonError {
            message: message.to_string(),
            offset,
        }
    }
}

impl fmt::Display for JsonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} at byte {}", self.message, self.offset)
    }
}
