//! Body framing decisions and the `BodyReader`.

use crate::checks::support::{expect, expect_any_error, expect_eq, expect_error, pieces, split_at};
use crate::error::Error;
use crate::http::{BodyFraming, BodyReader, ResponseHead, body_framing};

pub const NAMES: &[&str] = &[
    "framing_no_body_cases",
    "framing_transfer_encoding_and_length",
    "framing_rejects_bad_headers",
    "body_content_length_every_split",
    "body_content_length_incomplete",
    "body_until_close",
    "body_empty_and_zero_length",
    "body_chunked_incomplete",
];

pub fn run(name: &str) -> Option<Result<(), String>> {
    let result = match name {
        "framing_no_body_cases" => check_no_body_cases(),
        "framing_transfer_encoding_and_length" => check_transfer_encoding_and_length(),
        "framing_rejects_bad_headers" => check_rejects_bad_headers(),
        "body_content_length_every_split" => check_content_length_every_split(),
        "body_content_length_incomplete" => check_content_length_incomplete(),
        "body_until_close" => check_until_close(),
        "body_empty_and_zero_length" => check_empty_and_zero_length(),
        "body_chunked_incomplete" => check_chunked_incomplete(),
        _ => return None,
    };
    Some(result)
}

fn head(status: u16, pairs: &[(&str, &str)]) -> ResponseHead {
    let mut headers: Vec<(String, String)> = Vec::new();
    for pair in pairs {
        headers.push((String::from(pair.0), String::from(pair.1)));
    }
    ResponseHead {
        minor_version: 1,
        status,
        reason: String::new(),
        headers,
    }
}

fn framing(method: &str, status: u16, pairs: &[(&str, &str)]) -> Result<BodyFraming, Error> {
    body_framing(method, &head(status, pairs))
}

fn check_no_body_cases() -> Result<(), String> {
    let with_length: &[(&str, &str)] =
        &[("Content-Length", "10"), ("Transfer-Encoding", "chunked")];
    let cases: &[(&str, u16)] = &[
        ("HEAD", 200),
        ("head", 404),
        ("GET", 100),
        ("GET", 103),
        ("POST", 204),
        ("GET", 304),
        ("CONNECT", 200),
    ];
    for case in cases {
        let what = format!("{} -> {}", case.0, case.1);
        expect_eq(
            what.as_str(),
            &Ok(BodyFraming::Empty),
            &framing(case.0, case.1, with_length),
        )?;
    }
    expect_eq(
        "CONNECT refused has a body",
        &Ok(BodyFraming::ContentLength(3)),
        &framing("CONNECT", 403, &[("content-length", "3")]),
    )
}

fn check_transfer_encoding_and_length() -> Result<(), String> {
    let cases: &[(&[(&str, &str)], BodyFraming)] = &[
        (&[], BodyFraming::UntilClose),
        (&[("Transfer-Encoding", "chunked")], BodyFraming::Chunked),
        (&[("transfer-encoding", "Chunked")], BodyFraming::Chunked),
        (
            &[("Content-Length", "5"), ("Transfer-Encoding", "chunked")],
            BodyFraming::Chunked,
        ),
        (
            &[("Transfer-Encoding", "identity, chunked")],
            BodyFraming::Chunked,
        ),
        (
            &[("Transfer-Encoding", " , chunked , ")],
            BodyFraming::Chunked,
        ),
        (
            &[("Transfer-Encoding", "identity")],
            BodyFraming::UntilClose,
        ),
        (&[("Content-Length", "42")], BodyFraming::ContentLength(42)),
        (&[("Content-Length", " 0 ")], BodyFraming::ContentLength(0)),
        (&[("Content-Length", "7, 7")], BodyFraming::ContentLength(7)),
        (
            &[("Content-Length", "7"), ("content-length", "7")],
            BodyFraming::ContentLength(7),
        ),
        (
            &[("Content-Length", "18446744073709551615")],
            BodyFraming::ContentLength(u64::MAX),
        ),
    ];
    for (index, case) in cases.iter().enumerate() {
        expect_eq(
            format!("case {index}").as_str(),
            &Ok(case.1),
            &framing("GET", 200, case.0),
        )?;
    }
    Ok(())
}

fn check_rejects_bad_headers() -> Result<(), String> {
    let cases: &[&[(&str, &str)]] = &[
        &[("Transfer-Encoding", "gzip, chunked")],
        &[("Transfer-Encoding", "chunked, gzip")],
        &[("Transfer-Encoding", "chunked, chunked")],
        &[
            ("Transfer-Encoding", "chunked"),
            ("Transfer-Encoding", "chunked"),
        ],
        &[
            ("Transfer-Encoding", "gzip"),
            ("Transfer-Encoding", "chunked"),
        ],
        &[("Transfer-Encoding", "")],
        &[("Transfer-Encoding", "deflate")],
        &[("Content-Length", "")],
        &[("Content-Length", "-1")],
        &[("Content-Length", "+5")],
        &[("Content-Length", "0x10")],
        &[("Content-Length", "1 2")],
        &[("Content-Length", "5, 6")],
        &[("Content-Length", "5"), ("Content-Length", "6")],
        &[("Content-Length", "18446744073709551616")],
    ];
    for (index, case) in cases.iter().enumerate() {
        let error = expect_any_error(format!("case {index}").as_str(), framing("GET", 200, case))?;
        expect(
            format!("case {index} error {error:?}").as_str(),
            matches!(
                error,
                Error::BadContentLength { .. } | Error::UnsupportedTransferEncoding { .. }
            ),
        )?;
    }
    Ok(())
}

/// Runs a reader over the pushes; returns body, done-after-last-push and leftover.
fn read_body(framing: BodyFraming, pushes: &[&[u8]]) -> Result<(Vec<u8>, bool, usize), String> {
    let mut reader = BodyReader::new(framing);
    let mut out: Vec<u8> = Vec::new();
    let mut done = reader.is_done();
    for piece in pushes {
        done = reader
            .push(piece, &mut out)
            .map_err(|error: Error| format!("push failed: {error}"))?;
    }
    Ok((out, done, reader.leftover()))
}

fn check_content_length_every_split() -> Result<(), String> {
    let input: &[u8] = b"hello, worldEXTRA";
    for at in 0..=input.len() {
        let (body, done, leftover) = read_body(
            BodyFraming::ContentLength(12),
            split_at(input, at).as_slice(),
        )?;
        expect_eq(
            format!("body, split at {at}").as_str(),
            &b"hello, world".to_vec(),
            &body,
        )?;
        expect(format!("done, split at {at}").as_str(), done)?;
        expect_eq(
            format!("leftover, split at {at}").as_str(),
            &5usize,
            &leftover,
        )?;
    }
    let (body, done, _) = read_body(BodyFraming::ContentLength(12), pieces(input, 1).as_slice())?;
    expect_eq("byte by byte", &b"hello, world".to_vec(), &body)?;
    expect("done byte by byte", done)
}

fn check_content_length_incomplete() -> Result<(), String> {
    let mut reader = BodyReader::new(BodyFraming::ContentLength(10));
    let mut out: Vec<u8> = Vec::new();
    let done = reader
        .push(b"1234", &mut out)
        .map_err(|error: Error| error.to_string())?;
    expect("not done", !done)?;
    expect_error(
        "finish early",
        reader.finish(),
        &Error::IncompleteBody {
            detail: String::from("6 bytes of the content-length body are missing"),
        },
    )?;
    reader
        .push(b"567890", &mut out)
        .map_err(|error: Error| error.to_string())?;
    expect_eq("finish when complete", &Ok(()), &reader.finish())
}

fn check_until_close() -> Result<(), String> {
    let (body, done, leftover) = read_body(BodyFraming::UntilClose, &[b"abc", b"", b"def"])?;
    expect_eq("body", &b"abcdef".to_vec(), &body)?;
    expect("not done before close", !done)?;
    expect_eq("leftover", &0usize, &leftover)?;
    let mut reader = BodyReader::new(BodyFraming::UntilClose);
    expect_eq("finish", &Ok(()), &reader.finish())?;
    expect("done after finish", reader.is_done())
}

fn check_empty_and_zero_length() -> Result<(), String> {
    let framings: &[BodyFraming] = &[BodyFraming::Empty, BodyFraming::ContentLength(0)];
    for framing in framings {
        let (body, done, leftover) = read_body(*framing, &[b"xyz"])?;
        expect_eq("no body", &Vec::new(), &body)?;
        expect("done", done)?;
        expect_eq("leftover", &3usize, &leftover)?;
        let mut reader = BodyReader::new(*framing);
        expect_eq("finish", &Ok(()), &reader.finish())?;
    }
    Ok(())
}

fn check_chunked_incomplete() -> Result<(), String> {
    let mut reader = BodyReader::new(BodyFraming::Chunked);
    let mut out: Vec<u8> = Vec::new();
    let done = reader
        .push(b"3\r\nabc\r\n", &mut out)
        .map_err(|error: Error| error.to_string())?;
    expect("not done", !done)?;
    let error = expect_any_error("finish mid-body", reader.finish())?;
    expect(
        "incomplete-body error",
        matches!(error, Error::IncompleteBody { .. }),
    )?;
    let bad = reader.push(b"zz\r\n", &mut out);
    let error = expect_any_error("malformed chunk", bad)?;
    expect("chunk error", matches!(error, Error::BadChunk { .. }))?;
    let done = BodyReader::new(BodyFraming::Chunked)
        .push(b"0\r\n\r\nNEXT", &mut out)
        .map_err(|error: Error| error.to_string())?;
    expect("empty chunked body done", done)
}
