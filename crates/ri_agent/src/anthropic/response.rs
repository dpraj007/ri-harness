//! One HTTP response, assembled incrementally from the bytes the caller reads off the socket.
//!
//! `HeadParser` → `body_framing` → `BodyReader` → for a 2xx status `SseDecoder` → `StreamState`; for any
//! other status the body is collected and turned into the error text the Anthropic SDK puts in its
//! `APIError` (`<status> <JSON.stringify(body)>`), which is what Pi shows. Nothing here panics on any
//! input: every failure becomes an error message.
//!
//! Transport failures have no Pi counterpart byte for byte (Pi sees Node's fetch errors). Ri words
//! them so that Pi's retry classifier treats them as Pi treats its own: a response that never
//! started is `Connection error.: <reason>`; a body that was cut short keeps ri_wire's
//! `connection closed before the response body was complete: ...` text.

use ri_json::Json;
use ri_wire::http::{BodyReader, HeadParser, body_framing};
use ri_wire::sse::{SseDecoder, SseEvent};

use crate::anthropic::stream::{NoStreamObserver, StreamObserver, StreamState};
use crate::js::json::js_parse;
use crate::js::number::js_to_number;
use crate::types::AssistantMessage;

/// Cap on a non-2xx body that is kept for the error message.
const MAX_ERROR_BODY: usize = 1024 * 1024;

/// The assembled response.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelResponse {
    pub message: AssistantMessage,
    /// The HTTP status, once the head was read.
    pub status: Option<u16>,
    /// The `retry-after` header value, as sent.
    pub retry_after: Option<String>,
}

impl ModelResponse {
    /// `retry-after` as milliseconds, when it is a number of seconds.
    pub fn retry_after_ms(&self) -> Option<u64> {
        retry_after_ms(self.retry_after.as_deref())
    }
}

/// `retry-after` (seconds, possibly fractional) as milliseconds. HTTP dates are not read: Ri has no
/// clock in this crate.
pub fn retry_after_ms(value: Option<&str>) -> Option<u64> {
    let seconds = js_to_number(value?)?;
    if seconds.is_finite() && seconds >= 0.0 {
        Some((seconds * 1000.0).ceil() as u64)
    } else {
        None
    }
}

enum Phase {
    Head(HeadParser),
    Body { reader: BodyReader, success: bool },
    Done,
}

/// Turns pushed bytes into a `ModelResponse`.
pub struct ResponseAssembler {
    phase: Phase,
    status: Option<u16>,
    retry_after: Option<String>,
    sse: SseDecoder,
    stream: StreamState,
    events: Vec<SseEvent>,
    body: Vec<u8>,
    error_body: Vec<u8>,
    failure: Option<String>,
}

impl Default for ResponseAssembler {
    fn default() -> Self {
        ResponseAssembler::new()
    }
}

impl ResponseAssembler {
    pub fn new() -> ResponseAssembler {
        ResponseAssembler {
            phase: Phase::Head(HeadParser::new()),
            status: None,
            retry_after: None,
            sse: SseDecoder::new(),
            stream: StreamState::new(),
            events: Vec::new(),
            body: Vec::new(),
            error_body: Vec::new(),
            failure: None,
        }
    }

    /// Takes the next bytes. Returns true once the response is complete (or has failed), after which
    /// the caller can stop reading; later bytes are ignored.
    pub fn push(&mut self, bytes: &[u8]) -> bool {
        self.push_observed(bytes, &mut NoStreamObserver)
    }

    /// `push`, reporting streamed text to `observer`.
    pub fn push_observed(&mut self, bytes: &[u8], observer: &mut dyn StreamObserver) -> bool {
        let mut rest = bytes;
        while !rest.is_empty() {
            match &mut self.phase {
                Phase::Done => break,
                Phase::Head(parser) => match parser.push(rest) {
                    Ok(None) => break,
                    Ok(Some(parsed)) => {
                        rest = rest.get(parsed.consumed..).unwrap_or(&[]);
                        self.start_body(&parsed.head);
                    }
                    Err(error) => self.fail(format!("Connection error.: {error}")),
                },
                Phase::Body { reader, success } => {
                    let success = *success;
                    self.body.clear();
                    let result = reader.push(rest, &mut self.body);
                    rest = &[];
                    match result {
                        Ok(done) => {
                            self.take_body(success, observer);
                            if done {
                                self.end_body(success, observer);
                            }
                        }
                        Err(error) => self.fail(error.to_string()),
                    }
                }
            }
        }
        self.is_complete()
    }

    /// True once the whole response has been seen or it failed.
    pub fn is_complete(&self) -> bool {
        matches!(self.phase, Phase::Done)
    }

    /// The connection is closed (or the caller stops reading): the response as far as it got.
    pub fn finish(mut self) -> ModelResponse {
        self.finish_observed(&mut NoStreamObserver)
    }

    /// `finish`, reporting streamed text to `observer`.
    pub fn finish_observed(&mut self, observer: &mut dyn StreamObserver) -> ModelResponse {
        let phase = std::mem::replace(&mut self.phase, Phase::Done);
        match phase {
            Phase::Head(_) => self.fail(String::from(
                "Connection error.: the connection closed before a response arrived",
            )),
            Phase::Body {
                mut reader,
                success,
            } => match reader.finish() {
                Ok(()) => self.end_body(success, observer),
                // The events that arrived whole were delivered as they came; an event cut off by
                // the failure is dropped, as a failing fetch body ends Pi's event loop.
                Err(error) => self.fail(error.to_string()),
            },
            Phase::Done => {}
        }
        let message = match self.status {
            Some(status) if !(200..300).contains(&status) && self.failure.is_none() => {
                AssistantMessage::error(
                    format_http_error(status, self.error_body.as_slice()).as_str(),
                )
            }
            _ => {
                let mut stream = std::mem::take(&mut self.stream);
                if let Some(failure) = self.failure.take() {
                    stream.fail(failure.as_str());
                }
                stream.finish()
            }
        };
        let mut message = message;
        if message.stop_reason == crate::types::StopReason::Error {
            message.retry_after_ms = retry_after_ms(self.retry_after.as_deref());
        }
        ModelResponse {
            message,
            status: self.status,
            retry_after: self.retry_after.take(),
        }
    }

    fn start_body(&mut self, head: &ri_wire::http::ResponseHead) {
        if head.is_interim() {
            self.phase = Phase::Head(HeadParser::new());
            return;
        }
        self.status = Some(head.status);
        self.retry_after = head.header("retry-after").map(|v: &str| v.to_string());
        match body_framing("POST", head) {
            Ok(framing) => {
                let reader = BodyReader::new(framing);
                let success = (200..300).contains(&head.status);
                let done = reader.is_done();
                self.phase = Phase::Body { reader, success };
                if done {
                    self.end_body(success, &mut NoStreamObserver);
                }
            }
            Err(error) => self.fail(format!("Connection error.: {error}")),
        }
    }

    fn take_body(&mut self, success: bool, observer: &mut dyn StreamObserver) {
        if !success {
            let room = MAX_ERROR_BODY.saturating_sub(self.error_body.len());
            let take = room.min(self.body.len());
            self.error_body
                .extend_from_slice(self.body.get(..take).unwrap_or(&[]));
            return;
        }
        self.events.clear();
        if let Err(error) = self.sse.push(self.body.as_slice(), &mut self.events) {
            self.fail(error.to_string());
            return;
        }
        self.deliver(observer);
    }

    fn deliver(&mut self, observer: &mut dyn StreamObserver) {
        for event in &self.events {
            self.stream.handle(event, observer);
        }
        self.events.clear();
        if self.stream.has_failed() {
            // Pi stops reading at the first stream failure (an `error` event, a bad event).
            self.phase = Phase::Done;
        }
    }

    fn flush_sse(&mut self, observer: &mut dyn StreamObserver) {
        self.events.clear();
        match self.sse.finish(&mut self.events) {
            Ok(()) => self.deliver(observer),
            Err(error) => self.fail(error.to_string()),
        }
    }

    fn end_body(&mut self, success: bool, observer: &mut dyn StreamObserver) {
        if success && self.failure.is_none() && !self.stream.has_failed() {
            self.flush_sse(observer);
        }
        self.phase = Phase::Done;
    }

    fn fail(&mut self, message: String) {
        if self.failure.is_none() {
            self.failure = Some(message);
        }
        self.phase = Phase::Done;
    }
}

/// The Anthropic SDK's `APIError` message for a non-2xx response, which Pi shows as is:
/// `<status> <JSON.stringify(body)>` for a JSON body (or its `message` member when it has one),
/// `<status> <body>` for other text, `<status> status code (no body)` for an empty body.
pub fn format_http_error(status: u16, body: &[u8]) -> String {
    let without_bom = body.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(body);
    let text = String::from_utf8_lossy(without_bom).into_owned();
    let parsed = js_parse(text.as_str()).ok();
    let detail = match parsed.as_ref() {
        Some(value) if crate::js::json::is_truthy(value) => match value.get("message") {
            Some(Json::String(message)) if !message.is_empty() => message.clone(),
            Some(message) if crate::js::json::is_truthy(message) => ri_json::to_string(message),
            _ => ri_json::to_string(value),
        },
        _ => text,
    };
    if detail.is_empty() {
        format!("{status} status code (no body)")
    } else {
        format!("{status} {detail}")
    }
}
