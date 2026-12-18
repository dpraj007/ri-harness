//! Checks for the streaming UTF-8 decoder and for linear behaviour on large inputs.

use crate::bash_text::{BashEnd, FullOutputFile, bash_output};
use crate::checks::util::{same_bool, same_text, same_usize};
use crate::output_tail::OutputTail;
use crate::read_text::read_output;
use crate::truncate::{DEFAULT_MAX_BYTES, DEFAULT_MAX_LINES, truncate_head, truncate_tail};
use crate::utf8_stream::Utf8StreamDecoder;

/// read-streaming.test.ts "decodes multi-byte characters split across chunks and invalid UTF-8".
fn mixed_bytes() -> Vec<u8> {
    let mut bytes: Vec<u8> = "a\u{e9}\u{20ac}\u{1F600}\n\u{1F600}b\u{10348}\n"
        .as_bytes()
        .to_vec();
    bytes.extend_from_slice(&[
        0x61, 0xc3, 0x0a, 0xe2, 0x82, 0x0a, 0xff, 0xfe, 0x80, 0xf0, 0x9f, 0x98, 0x0a, 0xed, 0xa0,
        0x80,
    ]);
    bytes
}

fn decode_in_chunks(bytes: &[u8], size: usize) -> String {
    let mut decoder = Utf8StreamDecoder::new();
    let mut text = String::new();
    let mut start: usize = 0;
    while start < bytes.len() {
        let end = start.saturating_add(size).min(bytes.len());
        text.push_str(
            decoder
                .decode(bytes.get(start..end).unwrap_or(&[]))
                .as_str(),
        );
        start = end;
    }
    text.push_str(decoder.finish().as_str());
    text
}

pub fn check_stream_decoder_matches_whole_decoding() -> Result<(), String> {
    let bytes = mixed_bytes();
    // As Node's Buffer.toString and TextDecoder decode it: one U+FFFD per maximal invalid subpart.
    let expected = "a\u{e9}\u{20ac}\u{1F600}\n\u{1F600}b\u{10348}\na\u{fffd}\n\u{fffd}\n\u{fffd}\u{fffd}\u{fffd}\u{fffd}\n\u{fffd}\u{fffd}\u{fffd}";
    same_text(
        "from_utf8_lossy",
        expected,
        String::from_utf8_lossy(bytes.as_slice())
            .into_owned()
            .as_str(),
    )?;
    for size in [1usize, 2, 3, 4, 5, 4096].iter() {
        same_text(
            &format!("chunks of {size}"),
            expected,
            decode_in_chunks(bytes.as_slice(), *size).as_str(),
        )?;
    }
    Ok(())
}

pub fn check_stream_decoder_byte_order_mark() -> Result<(), String> {
    // new TextDecoder() drops a byte order mark only at the start of the stream.
    same_text(
        "leading",
        "hi",
        decode_in_chunks(b"\xef\xbb\xbfhi", 1).as_str(),
    )?;
    same_text(
        "middle",
        "h\u{feff}i",
        decode_in_chunks(b"h\xef\xbb\xbfi", 1).as_str(),
    )?;
    same_text(
        "second",
        "\u{feff}",
        decode_in_chunks(b"\xef\xbb\xbf\xef\xbb\xbf", 2).as_str(),
    )?;
    same_text(
        "cut short",
        "\u{fffd}",
        decode_in_chunks(b"\xef\xbb", 1).as_str(),
    )?;
    same_text(
        "after invalid",
        "\u{fffd}\u{feff}",
        decode_in_chunks(b"\xff\xef\xbb\xbf", 4096).as_str(),
    )
}

pub fn check_stream_decoder_holds_incomplete_sequences() -> Result<(), String> {
    let mut decoder = Utf8StreamDecoder::new();
    same_text("first half", "", decoder.decode(&[0xf0, 0x9f]).as_str())?;
    same_text(
        "second half",
        "\u{1F600}",
        decoder.decode(&[0x98, 0x80]).as_str(),
    )?;
    // E0 80 can never become a character, so nothing is held back.
    same_text(
        "invalid prefix",
        "\u{fffd}\u{fffd}",
        decoder.decode(&[0xe0, 0x80]).as_str(),
    )?;
    same_text("held lead", "", decoder.decode(&[0xe2]).as_str())?;
    same_text("flush", "\u{fffd}", decoder.finish().as_str())?;
    same_text("empty flush", "", decoder.finish().as_str())
}

fn many_lines(count: usize) -> String {
    let mut text = String::with_capacity(count * 12);
    for i in 0..count {
        text.push_str(format!("line {i:06}\n").as_str());
    }
    text
}

pub fn check_large_inputs_stay_linear() -> Result<(), String> {
    // About 48 MB of short lines plus a 16 MB line: a quadratic step would not finish.
    let text = many_lines(4_000_000);
    let head = truncate_head(text.as_str(), DEFAULT_MAX_LINES, DEFAULT_MAX_BYTES);
    same_usize("head lines", 2000, head.output_lines)?;
    let tail = truncate_tail(text.as_str(), DEFAULT_MAX_LINES, DEFAULT_MAX_BYTES);
    same_usize("tail lines", 2000, tail.output_lines)?;
    same_bool(
        "tail ends with the last line",
        true,
        tail.content.ends_with("line 3999999"),
    )?;
    let read = read_output(text.as_str(), "big.txt", Some(3_000_000), None)
        .map_err(|error: String| format!("read: {error}"))?;
    same_bool(
        "read notice",
        true,
        read.ends_with(
            "[Showing lines 3000000-3001999 of 4000001. Use offset=3002000 to continue.]",
        ),
    )?;

    let mut output = OutputTail::default();
    let bytes = text.as_bytes();
    let mut start: usize = 0;
    while start < bytes.len() {
        let end = start.saturating_add(65_536).min(bytes.len());
        output.push(bytes.get(start..end).unwrap_or(&[]))?;
        start = end;
    }
    output.push("w".repeat(16 * 1024 * 1024).as_bytes())?;
    output.finish();
    let file = FullOutputFile::Saved("/tmp/out.log".to_string());
    let result = bash_output(&output, Some(&file), &BashEnd::Exited(0));
    let expected_end =
        "\n\n[Showing last 50.0KB of line 4000001 (line is 16.0MB). Full output: /tmp/out.log]";
    same_bool("bash notice", true, result.text.ends_with(expected_end))
}
