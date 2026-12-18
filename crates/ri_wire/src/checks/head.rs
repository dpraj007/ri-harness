//! Response-head parser checks.

use crate::checks::support::{expect, expect_any_error, expect_eq, expect_error, pieces, split_at};
use crate::error::Error;
use crate::http::{HeadParser, MAX_HEADERS, ParsedHead, ResponseHead};

pub const NAMES: &[&str] = &[
    "head_parses_status_and_headers",
    "head_every_split_and_byte_by_byte",
    "head_bare_lf_line_ends",
    "head_empty_reason",
    "head_obsolete_folding",
    "head_malformed_status_lines",
    "head_malformed_header_lines",
    "head_size_and_count_limits",
    "head_push_after_finish_is_misuse",
    "head_interim_response_then_final",
];

pub fn run(name: &str) -> Option<Result<(), String>> {
    let result = match name {
        "head_parses_status_and_headers" => check_parses_status_and_headers(),
        "head_every_split_and_byte_by_byte" => check_every_split_and_byte_by_byte(),
        "head_bare_lf_line_ends" => check_bare_lf_line_ends(),
        "head_empty_reason" => check_empty_reason(),
        "head_obsolete_folding" => check_obsolete_folding(),
        "head_malformed_status_lines" => check_malformed_status_lines(),
        "head_malformed_header_lines" => check_malformed_header_lines(),
        "head_size_and_count_limits" => check_size_and_count_limits(),
        "head_push_after_finish_is_misuse" => check_push_after_finish_is_misuse(),
        "head_interim_response_then_final" => check_interim_response_then_final(),
        _ => return None,
    };
    Some(result)
}

const SAMPLE: &[u8] =
    b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nX-Multi: a\r\nset-cookie: one\r\n\
    Set-Cookie: two\r\nx-empty:\r\nx-spaces: \t  padded value \t\r\n\r\nBODY";

fn headers(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for pair in pairs {
        out.push((String::from(pair.0), String::from(pair.1)));
    }
    out
}

/// Feeds the pushes; returns the head, and the body bytes that followed it.
fn parse_pushes(pushes: &[&[u8]]) -> Result<(ResponseHead, Vec<u8>), String> {
    let mut parser = HeadParser::new();
    let mut result: Option<ResponseHead> = None;
    let mut rest: Vec<u8> = Vec::new();
    for piece in pushes {
        if result.is_some() {
            rest.extend_from_slice(piece);
            continue;
        }
        if let Some(parsed) = parser
            .push(piece)
            .map_err(|error: Error| format!("push failed: {error}"))?
        {
            rest.extend_from_slice(piece.get(parsed.consumed..).unwrap_or(b""));
            result = Some(parsed.head);
        }
    }
    match result {
        Some(head) => Ok((head, rest)),
        None => Err(String::from("head never completed")),
    }
}

fn parse_one(bytes: &[u8]) -> Result<ResponseHead, Error> {
    match HeadParser::new().push(bytes)? {
        Some(parsed) => Ok(parsed.head),
        None => Err(Error::Misuse {
            reason: "test input has no complete head",
        }),
    }
}

fn check_parses_status_and_headers() -> Result<(), String> {
    let parsed = HeadParser::new()
        .push(SAMPLE)
        .map_err(|error: Error| error.to_string())?;
    let Some(ParsedHead { head, consumed }) = parsed else {
        return Err(String::from("head not complete"));
    };
    expect_eq("consumed", &(SAMPLE.len() - 4), &consumed)?;
    expect_eq("minor version", &1u8, &head.minor_version)?;
    expect_eq("status", &200u16, &head.status)?;
    expect_eq("reason", &String::from("OK"), &head.reason)?;
    let expected = headers(&[
        ("Content-Type", "text/event-stream"),
        ("X-Multi", "a"),
        ("set-cookie", "one"),
        ("Set-Cookie", "two"),
        ("x-empty", ""),
        ("x-spaces", "padded value"),
    ]);
    expect_eq("headers", &expected, &head.headers)?;
    expect_eq(
        "case-insensitive lookup",
        &Some("text/event-stream"),
        &head.header("content-TYPE"),
    )?;
    expect_eq(
        "first of repeated",
        &Some("one"),
        &head.header("SET-COOKIE"),
    )?;
    expect_eq(
        "all of repeated",
        &vec!["one", "two"],
        &head.header_values("set-cookie"),
    )?;
    expect_eq("missing header", &None, &head.header("content-length"))?;
    expect("not interim", !head.is_interim())
}

fn check_every_split_and_byte_by_byte() -> Result<(), String> {
    let (expected, body) = parse_pushes(&[SAMPLE])?;
    expect_eq("body after head", &b"BODY".to_vec(), &body)?;
    for at in 0..=SAMPLE.len() {
        let (head, rest) = parse_pushes(split_at(SAMPLE, at).as_slice())?;
        expect_eq(format!("head, split at {at}").as_str(), &expected, &head)?;
        expect_eq(format!("body, split at {at}").as_str(), &body, &rest)?;
    }
    let bytewise: Vec<&[u8]> = pieces(SAMPLE, 1);
    let (head, rest) = parse_pushes(bytewise.as_slice())?;
    expect_eq("head, byte by byte", &expected, &head)?;
    expect_eq("body, byte by byte", &body, &rest)
}

fn check_bare_lf_line_ends() -> Result<(), String> {
    let (head, rest) = parse_pushes(&[b"HTTP/1.0 404 Not Found\nA: 1\nB:2\n\nrest"])?;
    expect_eq("status", &404u16, &head.status)?;
    expect_eq("minor", &0u8, &head.minor_version)?;
    expect_eq("reason", &String::from("Not Found"), &head.reason)?;
    expect_eq(
        "headers",
        &headers(&[("A", "1"), ("B", "2")]),
        &head.headers,
    )?;
    expect_eq("rest", &b"rest".to_vec(), &rest)?;
    // Mixed: a CRLF line then an LF blank line, and the reverse.
    let (head, _) = parse_pushes(&[b"HTTP/1.1 200 OK\r\nA: 1\n\r\n"])?;
    expect_eq("mixed headers", &headers(&[("A", "1")]), &head.headers)?;
    let (head, _) = parse_pushes(&[b"HTTP/1.1 200 OK\nA: 1\r\n\n"])?;
    expect_eq(
        "mixed headers, reversed",
        &headers(&[("A", "1")]),
        &head.headers,
    )
}

fn check_empty_reason() -> Result<(), String> {
    let inputs: &[&[u8]] = &[b"HTTP/1.1 204\r\n\r\n", b"HTTP/1.1 204 \r\n\r\n"];
    for input in inputs {
        let head = parse_one(input).map_err(|error: Error| error.to_string())?;
        expect_eq("status", &204u16, &head.status)?;
        expect_eq("reason", &String::new(), &head.reason)?;
    }
    let head = parse_one(b"HTTP/1.1 500 Internal \xe9rror\r\n\r\n")
        .map_err(|error: Error| error.to_string())?;
    expect_eq(
        "obs-text reason",
        &String::from("Internal \u{fffd}rror"),
        &head.reason,
    )
}

fn check_obsolete_folding() -> Result<(), String> {
    let head =
        parse_one(b"HTTP/1.1 200 OK\r\nX-Long: first\r\n  second\r\n\tthird\r\nNext: n\r\n\r\n")
            .map_err(|error: Error| error.to_string())?;
    expect_eq(
        "folded",
        &headers(&[("X-Long", "first second third"), ("Next", "n")]),
        &head.headers,
    )
}

fn check_malformed_status_lines() -> Result<(), String> {
    let cases: &[&[u8]] = &[
        b"\r\n",
        b"HTTP/2 200 OK\r\n\r\n",
        b"HTTP/2.0 200 OK\r\n\r\n",
        b"HTTP/1.2 200 OK\r\n\r\n",
        b"http/1.1 200 OK\r\n\r\n",
        b"ICY 200 OK\r\n\r\n",
        b"HTTP/1.1  200 OK\r\n\r\n",
        b"HTTP/1.1 20 OK\r\n\r\n",
        b"HTTP/1.1 2000 OK\r\n\r\n",
        b"HTTP/1.1 20x OK\r\n\r\n",
        b"HTTP/1.1 099 Low\r\n\r\n",
        b"HTTP/1.1 600 High\r\n\r\n",
        b"HTTP/1.1 200\tOK\r\n\r\n",
        b"HTTP/1.1 200 O\x00K\r\n\r\n",
        b"HTTP/1.1 200 OK\rX\r\n\r\n",
        b"HTTP/1.1\r\n\r\n",
        b"HTTP/1.1 \r\n\r\n",
    ];
    for case in cases {
        let error = expect_any_error(
            format!("status line {}", crate::ascii::quote(case)).as_str(),
            parse_one(case),
        )?;
        expect(
            format!("{error:?} is a status-line error").as_str(),
            matches!(error, Error::BadStatusLine { .. }),
        )?;
    }
    Ok(())
}

fn check_malformed_header_lines() -> Result<(), String> {
    let cases: &[&[u8]] = &[
        b"HTTP/1.1 200 OK\r\nNoColon\r\n\r\n",
        b"HTTP/1.1 200 OK\r\nBad Name: x\r\n\r\n",
        b"HTTP/1.1 200 OK\r\nName : x\r\n\r\n",
        b"HTTP/1.1 200 OK\r\n: x\r\n\r\n",
        b"HTTP/1.1 200 OK\r\nX: a\x00b\r\n\r\n",
        b"HTTP/1.1 200 OK\r\nX: a\rb\r\n\r\n",
        b"HTTP/1.1 200 OK\r\nX: a\x7fb\r\n\r\n",
        b"HTTP/1.1 200 OK\r\n continued\r\n\r\n",
        b"HTTP/1.1 200 OK\r\nX\x01: y\r\n\r\n",
        b"HTTP/1.1 200 OK\r\nX: a\r\n b\x02\r\n\r\n",
    ];
    for case in cases {
        let error = expect_any_error(
            format!("header {}", crate::ascii::quote(case)).as_str(),
            parse_one(case),
        )?;
        expect(
            format!("{error:?} is a header-line error").as_str(),
            matches!(error, Error::BadHeaderLine { .. }),
        )?;
    }
    Ok(())
}

fn check_size_and_count_limits() -> Result<(), String> {
    let head = b"HTTP/1.1 200 OK\r\nA: 1\r\n\r\n";
    let exact = HeadParser::with_limit(head.len())
        .push(head)
        .map_err(|error: Error| error.to_string())?;
    expect("head of exactly the limit is accepted", exact.is_some())?;
    let mut parser = HeadParser::with_limit(head.len() - 1);
    let over = parser.push(head);
    expect_error(
        "one byte over",
        over,
        &Error::HeadTooLarge {
            limit: head.len() - 1,
        },
    )?;

    // The default limit, reached across many pushes without a blank line.
    let mut parser = HeadParser::new();
    let mut result: Result<Option<ParsedHead>, Error> = parser.push(b"HTTP/1.1 200 OK\r\n");
    let filler = b"X-Filler: aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\r\n";
    let mut pushes = 0usize;
    while let Ok(None) = result {
        pushes += 1;
        if pushes > 2000 {
            return Err(String::from("the 64 KiB limit was never reached"));
        }
        result = parser.push(filler);
    }
    expect_error(
        "default limit",
        result,
        &Error::HeadTooLarge { limit: 64 * 1024 },
    )?;

    let mut many = b"HTTP/1.1 200 OK\r\n".to_vec();
    for index in 0..=MAX_HEADERS {
        many.extend_from_slice(format!("h{index}: v\r\n").as_bytes());
    }
    many.extend_from_slice(b"\r\n");
    expect_error(
        "too many headers",
        parse_one(many.as_slice()),
        &Error::TooManyHeaders { limit: MAX_HEADERS },
    )
}

fn check_push_after_finish_is_misuse() -> Result<(), String> {
    let mut parser = HeadParser::new();
    let first = parser
        .push(b"HTTP/1.1 200 OK\r\n\r\n")
        .map_err(|error: Error| error.to_string())?;
    expect("first head complete", first.is_some())?;
    let again = parser.push(b"more");
    let error = expect_any_error("push after finish", again)?;
    expect("misuse error", matches!(error, Error::Misuse { .. }))
}

fn check_interim_response_then_final() -> Result<(), String> {
    let input: &[u8] =
        b"HTTP/1.1 103 Early Hints\r\nLink: </a>\r\n\r\nHTTP/1.1 200 OK\r\nA: b\r\n\r\nbody";
    let first = HeadParser::new()
        .push(input)
        .map_err(|error: Error| error.to_string())?;
    let Some(first) = first else {
        return Err(String::from("interim head not complete"));
    };
    expect("103 is interim", first.head.is_interim())?;
    let rest = input.get(first.consumed..).unwrap_or(b"");
    let (second, body) = parse_pushes(&[rest])?;
    expect_eq("final status", &200u16, &second.status)?;
    expect("200 is not interim", !second.is_interim())?;
    expect_eq("body", &b"body".to_vec(), &body)
}
