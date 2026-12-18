//! Request serialisation checks: exact bytes and header-injection attempts.

use crate::checks::support::{expect, expect_any_error, expect_eq};
use crate::error::Error;
use crate::http::write_request;

pub const NAMES: &[&str] = &[
    "request_exact_bytes_post",
    "request_exact_bytes_get",
    "request_caller_framing_headers",
    "request_header_injection_rejected",
    "request_bad_method_and_target_rejected",
    "request_host_required",
    "request_errors_hide_header_values",
];

pub fn run(name: &str) -> Option<Result<(), String>> {
    let result = match name {
        "request_exact_bytes_post" => check_exact_bytes_post(),
        "request_exact_bytes_get" => check_exact_bytes_get(),
        "request_caller_framing_headers" => check_caller_framing_headers(),
        "request_header_injection_rejected" => check_header_injection_rejected(),
        "request_bad_method_and_target_rejected" => check_bad_method_and_target_rejected(),
        "request_host_required" => check_host_required(),
        "request_errors_hide_header_values" => check_errors_hide_header_values(),
        _ => return None,
    };
    Some(result)
}

fn headers(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for pair in pairs {
        out.push((String::from(pair.0), String::from(pair.1)));
    }
    out
}

fn written(
    method: &str,
    target: &str,
    pairs: &[(&str, &str)],
    body: &[u8],
) -> Result<Vec<u8>, Error> {
    let mut out: Vec<u8> = Vec::new();
    write_request(&mut out, method, target, headers(pairs).as_slice(), body)?;
    Ok(out)
}

fn expect_bytes(what: &str, expected: &[u8], actual: Result<Vec<u8>, Error>) -> Result<(), String> {
    match actual {
        Ok(bytes) => {
            if bytes.as_slice() == expected {
                Ok(())
            } else {
                Err(format!(
                    "{what}: expected {}, got {}",
                    crate::ascii::quote(expected),
                    crate::ascii::quote(bytes.as_slice())
                ))
            }
        }
        Err(error) => Err(format!("{what}: expected bytes, got error {error}")),
    }
}

fn check_exact_bytes_post() -> Result<(), String> {
    let body = br#"{"model":"claude","stream":true}"#;
    let pairs = [
        ("host", "api.anthropic.com"),
        ("x-api-key", "sk-test"),
        ("anthropic-version", "2023-06-01"),
        ("Content-Type", "application/json"),
        ("accept", "text/event-stream"),
    ];
    let expected = b"POST /v1/messages HTTP/1.1\r\nhost: api.anthropic.com\r\nx-api-key: sk-test\r\n\
        anthropic-version: 2023-06-01\r\nContent-Type: application/json\r\naccept: text/event-stream\r\n\
        content-length: 32\r\n\r\n{\"model\":\"claude\",\"stream\":true}";
    expect_bytes(
        "POST",
        expected,
        written("POST", "/v1/messages", &pairs, body),
    )?;
    // Appends to what is already in the buffer.
    let mut out = b"previous".to_vec();
    write_request(
        &mut out,
        "POST",
        "/",
        headers(&[("Host", "h")]).as_slice(),
        b"x",
    )
    .map_err(|error: Error| error.to_string())?;
    expect_bytes(
        "appended",
        b"previousPOST / HTTP/1.1\r\nHost: h\r\ncontent-length: 1\r\n\r\nx",
        Ok(out),
    )
}

fn check_exact_bytes_get() -> Result<(), String> {
    let pairs = [("Host", "[::1]:8080"), ("Accept", "*/*"), ("X-Empty", "")];
    let expected =
        b"GET /models?limit=10 HTTP/1.1\r\nHost: [::1]:8080\r\nAccept: */*\r\nX-Empty: \r\n\r\n";
    expect_bytes(
        "GET",
        expected,
        written("GET", "/models?limit=10", &pairs, b""),
    )?;
    let expected = b"OPTIONS * HTTP/1.1\r\nhost: h\r\n\r\n";
    expect_bytes(
        "asterisk target",
        expected,
        written("OPTIONS", "*", &[("host", "h")], b""),
    )
}

fn check_caller_framing_headers() -> Result<(), String> {
    let expected = b"PUT /x HTTP/1.1\r\nhost: h\r\nContent-Length: 3\r\n\r\nabc";
    expect_bytes(
        "own content-length",
        expected,
        written(
            "PUT",
            "/x",
            &[("host", "h"), ("Content-Length", "3")],
            b"abc",
        ),
    )?;
    let expected =
        b"POST /x HTTP/1.1\r\nhost: h\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n0\r\n\r\n";
    expect_bytes(
        "own transfer-encoding",
        expected,
        written(
            "POST",
            "/x",
            &[("host", "h"), ("Transfer-Encoding", "chunked")],
            b"3\r\nabc\r\n0\r\n\r\n",
        ),
    )?;
    let bad_cases: &[&[(&str, &str)]] = &[
        &[("host", "h"), ("content-length", "4")],
        &[("host", "h"), ("content-length", "abc")],
        &[("host", "h"), ("content-length", "-3")],
        &[
            ("host", "h"),
            ("content-length", "3"),
            ("Content-Length", "3"),
        ],
        &[
            ("host", "h"),
            ("content-length", "3"),
            ("transfer-encoding", "chunked"),
        ],
    ];
    for (index, pairs) in bad_cases.iter().enumerate() {
        let error = expect_any_error(
            format!("framing case {index}").as_str(),
            written("POST", "/x", pairs, b"abc"),
        )?;
        expect(
            format!("framing case {index}: {error:?}").as_str(),
            matches!(error, Error::InvalidRequest { .. }),
        )?;
    }
    Ok(())
}

fn check_header_injection_rejected() -> Result<(), String> {
    let attempts: &[(&str, &str)] = &[
        ("x-api-key", "secret\r\nX-Injected: 1"),
        ("x-api-key", "secret\nX-Injected: 1"),
        ("x-api-key", "secret\rX-Injected: 1"),
        ("x-api-key", "secret\r\n\r\nGET /evil HTTP/1.1"),
        ("x-api-key", "nul\0byte"),
        ("x-api-key", "bell\x07"),
        ("x-api-key", "del\x7f"),
        ("X-Injected: 1\r\nx-api-key", "v"),
        ("x-api-key:", "v"),
        ("x api key", "v"),
        ("", "v"),
        ("x-\u{e9}", "v"),
        ("x-tab\t", "v"),
    ];
    for (index, attempt) in attempts.iter().enumerate() {
        let mut out = b"keep".to_vec();
        let pairs = headers(&[("host", "h"), (attempt.0, attempt.1)]);
        let result = write_request(&mut out, "GET", "/", pairs.as_slice(), b"");
        let error = expect_any_error(format!("injection attempt {index}").as_str(), result)?;
        expect(
            format!("attempt {index}: {error:?}").as_str(),
            matches!(error, Error::InvalidRequest { .. }),
        )?;
        expect_eq(
            format!("attempt {index}: buffer unchanged").as_str(),
            &b"keep".to_vec(),
            &out,
        )?;
    }
    // A tab and non-ASCII text are allowed in values (HTAB and obs-text).
    expect_bytes(
        "tab and UTF-8 in a value",
        "GET / HTTP/1.1\r\nhost: h\r\nx-name: a\tb é\r\n\r\n".as_bytes(),
        written("GET", "/", &[("host", "h"), ("x-name", "a\tb é")], b""),
    )
}

fn check_bad_method_and_target_rejected() -> Result<(), String> {
    let cases: &[(&str, &str)] = &[
        ("", "/"),
        ("GET /evil", "/"),
        ("GET\r\n", "/"),
        ("G(ET", "/"),
        ("GET", ""),
        ("GET", "/a b"),
        ("GET", "/a\r\nHost: evil"),
        ("GET", "/a\nb"),
        ("GET", "/\u{e9}"),
        ("GET", "/a\tb"),
        ("GET", "/a\0"),
    ];
    for (index, case) in cases.iter().enumerate() {
        let error = expect_any_error(
            format!("case {index}").as_str(),
            written(case.0, case.1, &[("host", "h")], b""),
        )?;
        expect(
            format!("case {index}: {error:?}").as_str(),
            matches!(error, Error::InvalidRequest { .. }),
        )?;
    }
    Ok(())
}

fn check_host_required() -> Result<(), String> {
    let missing = written("GET", "/", &[("accept", "*/*")], b"");
    let error = expect_any_error("no host", missing)?;
    expect_eq(
        "no host message",
        &String::from("invalid HTTP request: expected exactly one host header, found 0"),
        &error.to_string(),
    )?;
    let twice = written("GET", "/", &[("host", "a"), ("HOST", "b")], b"");
    expect_any_error("two hosts", twice)?;
    Ok(())
}

fn check_errors_hide_header_values() -> Result<(), String> {
    let error = expect_any_error(
        "bad value",
        written(
            "GET",
            "/",
            &[("host", "h"), ("authorization", "Bearer sk-SECRET\r\n")],
            b"",
        ),
    )?;
    let message = error.to_string();
    expect(
        format!("message {message:?} names the header").as_str(),
        message.contains("authorization"),
    )?;
    expect(
        format!("message {message:?} hides the value").as_str(),
        !message.contains("SECRET"),
    )
}
