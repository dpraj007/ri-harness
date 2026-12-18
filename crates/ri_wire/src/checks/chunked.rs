//! Chunked transfer decoding checks.

use crate::checks::fixtures::chunk_encode;
use crate::checks::support::{expect, expect_any_error, expect_eq, expect_error, pieces, split_at};
use crate::error::Error;
use crate::http::{ChunkedDecoder, MAX_CHUNK_LINE_BYTES, MAX_TRAILER_BYTES};

pub const NAMES: &[&str] = &[
    "chunked_whole",
    "chunked_byte_by_byte",
    "chunked_every_split",
    "chunked_generated_body_every_split",
    "chunked_stops_at_end_of_body",
    "chunked_bare_lf_tolerated",
    "chunked_malformed_inputs",
    "chunked_size_overflow",
    "chunked_line_and_trailer_limits",
    "chunked_error_is_sticky",
];

pub fn run(name: &str) -> Option<Result<(), String>> {
    let result = match name {
        "chunked_whole" => check_whole(),
        "chunked_byte_by_byte" => check_byte_by_byte(),
        "chunked_every_split" => check_every_split(),
        "chunked_generated_body_every_split" => check_generated_body_every_split(),
        "chunked_stops_at_end_of_body" => check_stops_at_end_of_body(),
        "chunked_bare_lf_tolerated" => check_bare_lf_tolerated(),
        "chunked_malformed_inputs" => check_malformed_inputs(),
        "chunked_size_overflow" => check_size_overflow(),
        "chunked_line_and_trailer_limits" => check_line_and_trailer_limits(),
        "chunked_error_is_sticky" => check_error_is_sticky(),
        _ => return None,
    };
    Some(result)
}

/// Extensions (with a quoted `;`), upper- and lower-case hex, CRLF inside chunk data, trailers.
const SAMPLE: &[u8] =
    b"4\r\nWiki\r\n5;name=val\r\npedia\r\nE ; q=\"x;y\"\r\n in\r\n\r\nchunks.\r\n\
    a\r\n0123456789\r\n0\r\nExpires: never\r\nX-Trailer: 1\r\n\r\n";
const SAMPLE_BODY: &[u8] = b"Wikipedia in\r\n\r\nchunks.0123456789";

/// Decodes the pushes; fails unless the body completes and uses every byte.
fn decode(pushes: &[&[u8]]) -> Result<Vec<u8>, String> {
    let mut decoder = ChunkedDecoder::new();
    let mut out: Vec<u8> = Vec::new();
    for (index, piece) in pushes.iter().enumerate() {
        let used = decoder
            .push(piece, &mut out)
            .map_err(|error: Error| format!("push {index} failed: {error}"))?;
        expect_eq(
            format!("bytes used by push {index}").as_str(),
            &piece.len(),
            &used,
        )?;
    }
    expect("decoder done", decoder.is_done())?;
    Ok(out)
}

fn decode_one(bytes: &[u8]) -> Result<Vec<u8>, Error> {
    let mut decoder = ChunkedDecoder::new();
    let mut out: Vec<u8> = Vec::new();
    decoder.push(bytes, &mut out)?;
    if !decoder.is_done() {
        return Err(Error::Misuse {
            reason: "test input did not complete",
        });
    }
    Ok(out)
}

fn check_whole() -> Result<(), String> {
    expect_eq("body", &SAMPLE_BODY.to_vec(), &decode(&[SAMPLE])?)
}

fn check_byte_by_byte() -> Result<(), String> {
    expect_eq(
        "body",
        &SAMPLE_BODY.to_vec(),
        &decode(pieces(SAMPLE, 1).as_slice())?,
    )
}

fn check_every_split() -> Result<(), String> {
    for at in 0..=SAMPLE.len() {
        let body = decode(split_at(SAMPLE, at).as_slice())?;
        expect_eq(
            format!("split at {at}").as_str(),
            &SAMPLE_BODY.to_vec(),
            &body,
        )?;
    }
    Ok(())
}

fn check_generated_body_every_split() -> Result<(), String> {
    let mut body: Vec<u8> = Vec::new();
    for index in 0..600u32 {
        body.push(b'a' + (index % 26) as u8);
        if index % 50 == 0 {
            body.extend_from_slice("\r\né\n".as_bytes());
        }
    }
    let encoded = chunk_encode(body.as_slice());
    for at in 0..=encoded.len() {
        let decoded = decode(split_at(encoded.as_slice(), at).as_slice())?;
        expect_eq(
            format!("generated body, split at {at}").as_str(),
            &body,
            &decoded,
        )?;
    }
    let decoded = decode(pieces(encoded.as_slice(), 1).as_slice())?;
    expect_eq("generated body, byte by byte", &body, &decoded)
}

fn check_stops_at_end_of_body() -> Result<(), String> {
    let mut input = b"3\r\nabc\r\n0\r\n\r\n".to_vec();
    let body_len = input.len();
    input.extend_from_slice(b"HTTP/1.1 200 OK\r\n");
    let mut decoder = ChunkedDecoder::new();
    let mut out: Vec<u8> = Vec::new();
    let used = decoder
        .push(input.as_slice(), &mut out)
        .map_err(|error: Error| error.to_string())?;
    expect_eq("bytes used", &body_len, &used)?;
    expect("done", decoder.is_done())?;
    expect_eq("body", &b"abc".to_vec(), &out)?;
    let later = decoder
        .push(b"more", &mut out)
        .map_err(|error: Error| error.to_string())?;
    expect_eq("bytes used after done", &0usize, &later)
}

fn check_bare_lf_tolerated() -> Result<(), String> {
    expect_eq(
        "bare LF",
        &b"abcde".to_vec(),
        &decode(&[b"3\nabc\n2;x\nde\n0\nT: 1\n\n"])?,
    )
}

fn check_malformed_inputs() -> Result<(), String> {
    let cases: &[(&[u8], &str)] = &[
        (b"\r\n", "missing chunk size"),
        (b"x\r\n", "chunk size is not a hexadecimal number"),
        (b" 4\r\nWiki\r\n", "chunk size is not a hexadecimal number"),
        (b"-1\r\n", "chunk size is not a hexadecimal number"),
        (b"0x4\r\nWiki\r\n", "chunk size is not a hexadecimal number"),
        (b"4 4\r\nWiki\r\n", "chunk size is not a hexadecimal number"),
        (b";ext\r\n", "chunk size is not a hexadecimal number"),
        (b"4\rX", "CR without LF after the chunk size"),
        (b"4\r\nWikiX", "chunk data is not followed by CRLF"),
        (b"4\r\nWiki\rX", "CR without LF after chunk data"),
        (b"4;a\x00b\r\n", "control character in a chunk extension"),
        (b"0\r\nT: 1\rX", "CR without LF in the trailer section"),
    ];
    for case in cases {
        let error = expect_any_error(
            format!("input {}", crate::ascii::quote(case.0)).as_str(),
            decode_one(case.0),
        )?;
        expect_eq(
            format!("error for {}", crate::ascii::quote(case.0)).as_str(),
            &Error::BadChunk { reason: case.1 },
            &error,
        )?;
    }
    Ok(())
}

fn check_size_overflow() -> Result<(), String> {
    expect_error(
        "2^64",
        decode_one(b"10000000000000000\r\n"),
        &Error::ChunkSizeOverflow,
    )?;
    expect_error(
        "many digits",
        decode_one(b"FFFFFFFFFFFFFFFFFF\r\n"),
        &Error::ChunkSizeOverflow,
    )?;
    // The largest size parses; the body is then simply incomplete.
    let mut decoder = ChunkedDecoder::new();
    let mut out: Vec<u8> = Vec::new();
    let used = decoder
        .push(b"FFFFFFFFFFFFFFFF\r\nabc", &mut out)
        .map_err(|error: Error| error.to_string())?;
    expect_eq("used", &21usize, &used)?;
    expect_eq("data so far", &b"abc".to_vec(), &out)?;
    // Leading zeros are allowed.
    expect_eq(
        "leading zeros",
        &b"z".to_vec(),
        &decode(&[b"000000000000000000000001\r\nz\r\n0\r\n\r\n"])?,
    )
}

fn check_line_and_trailer_limits() -> Result<(), String> {
    let mut long_line = b"1;".to_vec();
    long_line.extend_from_slice("e".repeat(MAX_CHUNK_LINE_BYTES).as_bytes());
    long_line.extend_from_slice(b"\r\nx\r\n0\r\n\r\n");
    expect_error(
        "long size line",
        decode_one(long_line.as_slice()),
        &Error::BadChunk {
            reason: "chunk size line is too long",
        },
    )?;

    let mut long_trailer = b"0\r\nX-Padding: ".to_vec();
    long_trailer.extend_from_slice("p".repeat(MAX_TRAILER_BYTES).as_bytes());
    long_trailer.extend_from_slice(b"\r\n\r\n");
    expect_error(
        "large trailer section",
        decode_one(long_trailer.as_slice()),
        &Error::BadChunk {
            reason: "trailer section is too large",
        },
    )
}

fn check_error_is_sticky() -> Result<(), String> {
    let mut decoder = ChunkedDecoder::new();
    let mut out: Vec<u8> = Vec::new();
    let first = decoder.push(b"zz\r\n", &mut out);
    expect_any_error("bad size", first)?;
    let second = decoder.push(b"3\r\nabc\r\n0\r\n\r\n", &mut out);
    let error = expect_any_error("push after failure", second)?;
    expect(
        "misuse after failure",
        matches!(error, Error::Misuse { .. }),
    )?;
    expect("not done", !decoder.is_done())
}
