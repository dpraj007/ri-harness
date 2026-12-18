//! Garbage in, no panic out: pseudo-random and mutated inputs through every parser. A failure here
//! shows up as a panic (a crashed check), which is exactly what these inputs must never cause.

use crate::checks::fixtures::chunked_sse_response;
use crate::http::{BodyReader, ChunkedDecoder, HeadParser, ResponseHead, body_framing};
use crate::sse::{SseDecoder, SseEvent};
use crate::url::{Url, join_path};

pub const NAMES: &[&str] = &["robust_random_inputs", "robust_mutated_response"];

pub fn run(name: &str) -> Option<Result<(), String>> {
    let result = match name {
        "robust_random_inputs" => check_random_inputs(),
        "robust_mutated_response" => check_mutated_response(),
        _ => return None,
    };
    Some(result)
}

/// Bytes that matter to the parsers, so random inputs hit interesting paths.
const ALPHABET: &[u8] = b"\r\n\r\n::  \t;,.-[]@/?#%0123456789abcdefABCDEFxHTP/1.chunkedata\x00\x7f\xff\xe2\x82\xef\xbb\xbf";

/// xorshift64: deterministic, so a failure reproduces.
struct Rng {
    state: u64,
}

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.state = x;
        x
    }

    fn below(&mut self, bound: usize) -> usize {
        if bound == 0 {
            0
        } else {
            (self.next() % bound as u64) as usize
        }
    }

    fn bytes(&mut self, max_len: usize) -> Vec<u8> {
        let len = self.below(max_len + 1);
        let mut out: Vec<u8> = Vec::with_capacity(len);
        for _ in 0..len {
            let byte = ALPHABET
                .get(self.below(ALPHABET.len()))
                .copied()
                .unwrap_or(b'x');
            out.push(byte);
        }
        out
    }
}

/// Feeds `input` (split at `cut`) to every parser. Errors are fine; panics are not.
fn exercise(input: &[u8], cut: usize) {
    let first = input.get(..cut).unwrap_or(b"");
    let second = input.get(cut..).unwrap_or(b"");

    let mut sse = SseDecoder::with_limit(64);
    let mut events: Vec<SseEvent> = Vec::new();
    let _ = sse.push(first, &mut events);
    let _ = sse.push(second, &mut events);
    let _ = sse.finish(&mut events);

    let mut chunked = ChunkedDecoder::new();
    let mut out: Vec<u8> = Vec::new();
    let _ = chunked.push(first, &mut out);
    let _ = chunked.push(second, &mut out);

    let mut head = HeadParser::with_limit(48);
    let mut parsed = head.push(first);
    if let Ok(None) = parsed {
        parsed = head.push(second);
    }
    if let Ok(Some(done)) = parsed {
        exercise_body(&done.head, input.get(done.consumed..).unwrap_or(b""));
    }

    let text = String::from_utf8_lossy(input).into_owned();
    let _ = Url::parse(text.as_str());
    let _ = Url::parse(format!("https://{text}").as_str());
    let _ = join_path(text.as_str(), text.as_str());
}

fn exercise_body(head: &ResponseHead, rest: &[u8]) {
    for method in &["GET", "HEAD"] {
        if let Ok(framing) = body_framing(method, head) {
            let mut reader = BodyReader::new(framing);
            let mut out: Vec<u8> = Vec::new();
            let _ = reader.push(rest, &mut out);
            let _ = reader.finish();
        }
    }
}

fn check_random_inputs() -> Result<(), String> {
    let mut rng = Rng {
        state: 0x9e37_79b9_7f4a_7c15,
    };
    for _ in 0..3000 {
        let input = rng.bytes(80);
        let cut = rng.below(input.len() + 1);
        exercise(input.as_slice(), cut);
    }
    // Prefixes that get the head parser past the status line.
    for _ in 0..2000 {
        let mut input = b"HTTP/1.1 200 OK\r\n".to_vec();
        input.extend_from_slice(rng.bytes(60).as_slice());
        let cut = rng.below(input.len() + 1);
        exercise(input.as_slice(), cut);
    }
    Ok(())
}

fn check_mutated_response() -> Result<(), String> {
    let response = chunked_sse_response();
    let mut rng = Rng {
        state: 0x2545_f491_4f6c_dd1d,
    };
    for position in 0..response.len() {
        let mut mutated = response.clone();
        let replacement = ALPHABET
            .get(rng.below(ALPHABET.len()))
            .copied()
            .unwrap_or(b'x');
        if let Some(byte) = mutated.get_mut(position) {
            *byte = replacement;
        }
        let mut head = HeadParser::new();
        let mut sse = SseDecoder::new();
        let mut events: Vec<SseEvent> = Vec::new();
        if let Ok(Some(done)) = head.push(mutated.as_slice())
            && let Ok(framing) = body_framing("POST", &done.head)
        {
            let mut reader = BodyReader::new(framing);
            let mut body: Vec<u8> = Vec::new();
            let _ = reader.push(mutated.get(done.consumed..).unwrap_or(b""), &mut body);
            let _ = reader.finish();
            let _ = sse.push(body.as_slice(), &mut events);
            let _ = sse.finish(&mut events);
        }
    }
    Ok(())
}
