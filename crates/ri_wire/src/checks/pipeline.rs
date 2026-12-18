//! End to end: response bytes through `HeadParser`, `body_framing`, `BodyReader` and `SseDecoder`,
//! the way the transport crate will drive them.

use crate::checks::fixtures::{
    FULL_STREAM_EVENTS, api_sse_body, chunked_sse_response, expected_events, pi_sse_body,
};
use crate::checks::support::{expect_eq, pieces, split_at};
use crate::error::Error;
use crate::http::{BodyReader, HeadParser, ResponseHead, body_framing};
use crate::sse::{SseDecoder, SseEvent};

pub const NAMES: &[&str] = &[
    "pipeline_chunked_sse_whole",
    "pipeline_chunked_sse_byte_by_byte",
    "pipeline_chunked_sse_every_split",
    "pipeline_content_length_sse",
    "pipeline_until_close_sse",
];

pub fn run(name: &str) -> Option<Result<(), String>> {
    let result = match name {
        "pipeline_chunked_sse_whole" => check_chunked_whole(),
        "pipeline_chunked_sse_byte_by_byte" => check_chunked_byte_by_byte(),
        "pipeline_chunked_sse_every_split" => check_chunked_every_split(),
        "pipeline_content_length_sse" => check_content_length(),
        "pipeline_until_close_sse" => check_until_close(),
        _ => return None,
    };
    Some(result)
}

/// The state of one response being read.
struct Pipeline {
    head_parser: HeadParser,
    head: Option<ResponseHead>,
    body: Option<BodyReader>,
    sse: SseDecoder,
    body_bytes: Vec<u8>,
    events: Vec<SseEvent>,
}

impl Pipeline {
    fn new() -> Pipeline {
        Pipeline {
            head_parser: HeadParser::new(),
            head: None,
            body: None,
            sse: SseDecoder::new(),
            body_bytes: Vec::new(),
            events: Vec::new(),
        }
    }

    fn feed(&mut self, bytes: &[u8]) -> Result<(), Error> {
        let mut rest = bytes;
        if self.head.is_none() {
            let Some(parsed) = self.head_parser.push(bytes)? else {
                return Ok(());
            };
            self.body = Some(BodyReader::new(body_framing("POST", &parsed.head)?));
            self.head = Some(parsed.head);
            rest = bytes.get(parsed.consumed..).unwrap_or(b"");
        }
        if let Some(reader) = self.body.as_mut() {
            self.body_bytes.clear();
            reader.push(rest, &mut self.body_bytes)?;
            self.sse
                .push(self.body_bytes.as_slice(), &mut self.events)?;
        }
        Ok(())
    }

    /// End of stream. Returns the status and every event.
    fn close(mut self) -> Result<(u16, Vec<SseEvent>), Error> {
        let Some(reader) = self.body.as_mut() else {
            return Err(Error::Misuse {
                reason: "stream ended before the response head",
            });
        };
        reader.finish()?;
        self.sse.finish(&mut self.events)?;
        let status = self
            .head
            .as_ref()
            .map(|head: &ResponseHead| head.status)
            .unwrap_or(0);
        Ok((status, self.events))
    }
}

fn run_pipeline(pushes: &[&[u8]]) -> Result<(u16, Vec<SseEvent>), String> {
    let mut pipeline = Pipeline::new();
    for piece in pushes {
        pipeline
            .feed(piece)
            .map_err(|error: Error| format!("feed failed: {error}"))?;
    }
    pipeline
        .close()
        .map_err(|error: Error| format!("close failed: {error}"))
}

fn expect_full_stream(what: &str, pushes: &[&[u8]]) -> Result<(), String> {
    let (status, events) = run_pipeline(pushes)?;
    expect_eq(format!("{what}: status").as_str(), &200u16, &status)?;
    expect_eq(
        format!("{what}: events").as_str(),
        &expected_events(FULL_STREAM_EVENTS),
        &events,
    )
}

fn check_chunked_whole() -> Result<(), String> {
    let response = chunked_sse_response();
    expect_full_stream("whole", &[response.as_slice()])
}

fn check_chunked_byte_by_byte() -> Result<(), String> {
    let response = chunked_sse_response();
    expect_full_stream("byte by byte", pieces(response.as_slice(), 1).as_slice())
}

fn check_chunked_every_split() -> Result<(), String> {
    let response = chunked_sse_response();
    for at in 0..=response.len() {
        expect_full_stream(
            format!("split at {at}").as_str(),
            split_at(response.as_slice(), at).as_slice(),
        )?;
    }
    Ok(())
}

fn check_content_length() -> Result<(), String> {
    let body = api_sse_body(FULL_STREAM_EVENTS, "\r\n");
    let mut response = format!(
        "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ncontent-length: {}\r\n\r\n",
        body.len()
    )
    .into_bytes();
    response.extend_from_slice(body.as_bytes());
    for size in &[1usize, 2, 5, 64, 4096] {
        let size = *size;
        expect_full_stream(
            format!("content-length, pieces of {size}").as_str(),
            pieces(response.as_slice(), size).as_slice(),
        )?;
    }
    // A truncated content-length body fails at close.
    let cut = response.get(..response.len() - 1).unwrap_or(b"");
    let result = run_pipeline(&[cut]);
    match result {
        Err(message)
            if message.contains("connection closed before the response body was complete") =>
        {
            Ok(())
        }
        other => Err(format!(
            "truncated body: expected an incomplete-body error, got {other:?}"
        )),
    }
}

fn check_until_close() -> Result<(), String> {
    // HTTP/1.0 style: no length, the server closes. Pi's body shape, without a final blank line.
    let body = pi_sse_body(FULL_STREAM_EVENTS);
    let mut response = b"HTTP/1.0 200 OK\ncontent-type: text/event-stream\n\n".to_vec();
    response.extend_from_slice(body.as_bytes());
    for size in &[1usize, 3, 17, 1000] {
        let size = *size;
        expect_full_stream(
            format!("until close, pieces of {size}").as_str(),
            pieces(response.as_slice(), size).as_slice(),
        )?;
    }
    Ok(())
}
