//! Checks for nesting, repeated keys, malformed documents and error offsets.

use crate::checks::support::{
    collect, expect_error, expect_json, expect_text, parse_err, parse_ok,
};
use crate::{Json, MAX_DEPTH, parse_str, to_string};

fn nested_arrays(depth: usize) -> String {
    let mut text = "[".repeat(depth);
    text.push_str("]".repeat(depth).as_str());
    text
}

fn nested_objects(depth: usize) -> String {
    let mut text = r#"{"a":"#.repeat(depth);
    text.push_str("null");
    text.push_str("}".repeat(depth).as_str());
    text
}

pub fn check_depth_limit() -> Result<(), String> {
    let limit: usize = MAX_DEPTH;
    let limit_message = format!("nesting deeper than {limit} levels");
    let at_limit = nested_arrays(MAX_DEPTH);
    let mut results: Vec<Result<(), String>> = vec![
        parse_ok(at_limit.as_bytes()).map(|_| ()),
        parse_ok(nested_objects(MAX_DEPTH).as_bytes()).map(|_| ()),
        expect_error(
            nested_arrays(MAX_DEPTH + 1).as_bytes(),
            limit_message.as_str(),
            MAX_DEPTH,
        ),
        expect_error(
            nested_objects(MAX_DEPTH + 1).as_bytes(),
            limit_message.as_str(),
            MAX_DEPTH * 5,
        ),
    ];
    // Writing the deepest accepted value gives back the same text.
    if let Ok(value) = parse_ok(at_limit.as_bytes()) {
        results.push(expect_text(
            "deep array output",
            to_string(&value).as_str(),
            at_limit.as_str(),
        ));
    }
    collect(results)
}

/// Far too deep input fails with an error instead of overflowing the stack.
pub fn check_deep_input_does_not_crash() -> Result<(), String> {
    let limit: usize = MAX_DEPTH;
    let limit_message = format!("nesting deeper than {limit} levels");
    let opens = "[".repeat(100_000);
    let mixed = r#"[{"a":"#.repeat(50_000);
    collect(vec![
        expect_error(opens.as_bytes(), limit_message.as_str(), MAX_DEPTH),
        expect_error(mixed.as_bytes(), limit_message.as_str(), 128 * 6),
    ])
}

/// A repeated key keeps its first position and its last value, as in JavaScript.
pub fn check_duplicate_keys() -> Result<(), String> {
    let small = parse_str(r#"{"a":1,"b":2,"a":3,"c":4,"a":5}"#);
    let mut results: Vec<Result<(), String>> = Vec::new();
    match small {
        Ok(value) => results.push(expect_text(
            "small",
            to_string(&value).as_str(),
            r#"{"a":5,"b":2,"c":4}"#,
        )),
        Err(e) => results.push(Err(format!("small object rejected: {e}"))),
    }
    // Large enough to take the sorted path: keys k0..k39, then k5, k39 and k0 again.
    let mut text = String::from("{");
    let mut expected = String::from("{");
    for i in 0..40 {
        text.push_str(format!("\"k{i}\":{i},").as_str());
        let value = match i {
            0 => 102,
            5 => 100,
            39 => 101,
            _ => i,
        };
        expected.push_str(format!("\"k{i}\":{value},").as_str());
    }
    text.push_str(r#""k5":100,"k39":101,"k0":102}"#);
    expected.pop();
    expected.push('}');
    match parse_str(text.as_str()) {
        Ok(value) => {
            results.push(expect_text(
                "large",
                to_string(&value).as_str(),
                expected.as_str(),
            ));
            results.push(match value.get("k5").and_then(|v: &Json| v.as_i64()) {
                Some(100) => Ok(()),
                other => Err(format!("large: get(\"k5\") gave {other:?}")),
            });
        }
        Err(e) => results.push(Err(format!("large object rejected: {e}"))),
    }
    // Keys are compared after unescaping.
    match parse_str(r#"{"a":1,"\u0061":2}"#) {
        Ok(value) => results.push(expect_text(
            "escaped key",
            to_string(&value).as_str(),
            r#"{"a":2}"#,
        )),
        Err(e) => results.push(Err(format!("escaped key rejected: {e}"))),
    }
    collect(results)
}

pub fn check_rejects_malformed_documents() -> Result<(), String> {
    // All valid UTF-8, so `&str` literals avoid coercing byte arrays of different lengths in one table.
    let bad: &[&str] = &[
        "",
        " ",
        "\n\t\r ",
        "[1,]",
        "[1,,2]",
        "[,1]",
        "{\"a\":1,}",
        "{,}",
        "[1 2]",
        "{\"a\" 1}",
        "{\"a\":}",
        "{a:1}",
        "{'a':1}",
        "{1:1}",
        "['a']",
        "[1] // c",
        "/* c */ 1",
        "# c\n1",
        "[1]]",
        "[1",
        "{\"a\":1",
        "1 2",
        "tru",
        "True",
        "nul",
        "nulll",
        "falsey",
        "NaN",
        "[Infinity]",
        "-Infinity",
        "undefined",
        "\u{feff}{}",
        "\u{feff}",
        "\u{c}1",
        "1\u{c}",
        "[1]\u{0}",
        "\u{a0}1",
        "{}}",
        "]",
        "}",
        ":",
        ",",
        "[1]\u{2028}",
    ];
    let mut failures: Vec<String> = Vec::new();
    for input in bad {
        if let Err(message) = parse_err(input.as_bytes()) {
            failures.push(message);
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join("\n  "))
    }
}

pub fn check_accepts_whitespace_and_scalars() -> Result<(), String> {
    collect(vec![
        parse_ok(b" \t\n\r[ 1 ,\n2 ] \r\n").and_then(|v: Json| {
            expect_json(
                "spaced array",
                &v,
                &Json::Array(vec![Json::int(1), Json::int(2)]),
            )
        }),
        parse_ok(b" { \"a\" : [ ] , \"b\" : { } } ").map(|_| ()),
        parse_ok(b"null").and_then(|v: Json| expect_json("null", &v, &Json::Null)),
        parse_ok(b"true").and_then(|v: Json| expect_json("true", &v, &Json::Bool(true))),
        parse_ok(b" false ").and_then(|v: Json| expect_json("false", &v, &Json::Bool(false))),
        parse_ok(b"\"s\"").and_then(|v: Json| expect_json("string", &v, &Json::string("s"))),
        parse_ok(b"0").and_then(|v: Json| expect_json("zero", &v, &Json::int(0))),
    ])
}

/// Error offsets point at the first byte that cannot be accepted, and `Display` names it.
pub fn check_error_offsets() -> Result<(), String> {
    let mut results: Vec<Result<(), String>> = vec![
        expect_error(b"", "unexpected end of input", 0),
        expect_error(b"   ", "unexpected end of input", 3),
        expect_error(b"[1,]", "expected a value", 3),
        expect_error(b"[1 2]", "expected ',' or ']'", 3),
        expect_error(b"[1", "unexpected end of input", 2),
        expect_error(b"{\"a\" 1}", "expected ':'", 5),
        expect_error(b"{\"a\":1 \"b\":2}", "expected ',' or '}'", 7),
        expect_error(b"{\"a\":1,}", "expected a string key", 7),
        expect_error(b"{1:2}", "expected a string key", 1),
        expect_error(b"{\"a\":", "unexpected end of input", 5),
        expect_error(b"  tru", "invalid literal", 2),
        expect_error(b"[nul]", "invalid literal", 1),
        expect_error(b"{} x", "unexpected characters after the value", 3),
        expect_error(b"\xEF\xBB\xBF{}", "byte order mark is not allowed", 0),
        expect_error(b"[-]", "invalid number", 2),
        expect_error(b"[01]", "expected ',' or ']'", 2),
        expect_error(b"1.e5", "invalid number", 2),
        expect_error(b"\"ab", "unterminated string", 3),
    ];
    match parse_str("[1,\n  2,\n  oops]") {
        Ok(v) => results.push(Err(format!("accepted {v:?}"))),
        Err(e) => results.push(expect_text(
            "Display",
            e.to_string().as_str(),
            "expected a value at byte 11",
        )),
    }
    collect(results)
}
