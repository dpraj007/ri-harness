//! The JSON value type, its accessors and its builder methods.

use crate::number;

/// A JSON value.
#[derive(Debug, Clone, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    /// A number, kept as its validated source text (e.g. "12", "-0.5", "1e9") so no precision is lost
    /// and no float formatting is needed to write it back.
    Number(String),
    String(String),
    Array(Vec<Json>),
    /// Key order is preserved. A repeated key keeps its first position and its last value (as JavaScript does).
    Object(Vec<(String, Json)>),
}

impl Json {
    /// The member named `key` of an object. `None` for a missing key or a value that is not an object.
    pub fn get(&self, key: &str) -> Option<&Json> {
        if let Json::Object(members) = self {
            for (name, value) in members {
                if name.as_str() == key {
                    return Some(value);
                }
            }
        }
        None
    }

    /// Element `index` of an array. `None` when out of range or not an array.
    pub fn at(&self, index: usize) -> Option<&Json> {
        match self {
            Json::Array(items) => items.get(index),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Json::String(text) => Some(text.as_str()),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Json::Bool(flag) => Some(*flag),
            _ => None,
        }
    }

    /// The number as an `i64` if it is exactly integral and in range ("1e3" and "5.0" qualify, "1.5" does not).
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Json::Number(text) => number::to_i64(text.as_str()),
            _ => None,
        }
    }

    /// The number as a `u64` if it is exactly integral, not negative (except "-0") and in range.
    pub fn as_u64(&self) -> Option<u64> {
        match self {
            Json::Number(text) => number::to_u64(text.as_str()),
            _ => None,
        }
    }

    /// The number as the nearest `f64`. `None` if its magnitude overflows to infinity (e.g. "1e400").
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Json::Number(text) => number::to_f64(text.as_str()),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[Json]> {
        match self {
            Json::Array(items) => Some(items.as_slice()),
            _ => None,
        }
    }

    pub fn as_object(&self) -> Option<&[(String, Json)]> {
        match self {
            Json::Object(members) => Some(members.as_slice()),
            _ => None,
        }
    }

    pub fn is_null(&self) -> bool {
        matches!(self, Json::Null)
    }

    /// The name JavaScript's `typeof` would use, with "null" and "array" told apart.
    pub fn type_name(&self) -> &'static str {
        match self {
            Json::Null => "null",
            Json::Bool(_) => "boolean",
            Json::Number(_) => "number",
            Json::String(_) => "string",
            Json::Array(_) => "array",
            Json::Object(_) => "object",
        }
    }

    pub fn string(text: &str) -> Json {
        Json::String(text.to_string())
    }

    pub fn int(n: i64) -> Json {
        Json::Number(n.to_string())
    }

    pub fn uint(n: u64) -> Json {
        Json::Number(n.to_string())
    }

    /// A number from its JSON text, e.g. `Json::number("0.7")`. `None` unless `text` is exactly one
    /// number in RFC 8259 grammar, so the stored text is always valid to write back out.
    pub fn number(text: &str) -> Option<Json> {
        if number::is_valid(text.as_bytes()) {
            Some(Json::Number(text.to_string()))
        } else {
            None
        }
    }

    pub fn object() -> Json {
        Json::Object(Vec::new())
    }

    pub fn array() -> Json {
        Json::Array(Vec::new())
    }

    /// On an object, replaces the value of `key` in place or appends it, and returns true.
    /// On any other value, does nothing and returns false.
    pub fn set(&mut self, key: &str, value: Json) -> bool {
        let Json::Object(members) = self else {
            return false;
        };
        for member in members.iter_mut() {
            if member.0.as_str() == key {
                member.1 = value;
                return true;
            }
        }
        members.push((key.to_string(), value));
        true
    }

    /// On an array, appends `value` and returns true. On any other value, does nothing and returns false.
    pub fn push(&mut self, value: Json) -> bool {
        match self {
            Json::Array(items) => {
                items.push(value);
                true
            }
            _ => false,
        }
    }
}
