//! Bounded-memory tracking of streamed command output: the text side of Pi's `OutputAccumulator`.
//!
//! Ported from Pi's `packages/coding-agent/src/core/tools/output-accumulator.ts` (MIT, Copyright (c)
//! 2026 Earendil Inc.). Only the decoded tail of the output is kept (between 2x and 4x the byte limit),
//! plus the counts the notices need. Writing the full output to a file is the caller's job:
//! `needs_full_output_file` says when Pi starts doing that.

use crate::js_text::{is_js_blank, suffix};
use crate::truncate::{
    DEFAULT_MAX_BYTES, DEFAULT_MAX_LINES, TruncatedBy, TruncationResult, truncate_tail,
};
use crate::utf8_stream::Utf8StreamDecoder;

/// Pi's message when output arrives after `finish`.
pub const FINISHED_ERROR: &str = "Cannot append to a finished output accumulator";

/// The decoded tail of a command's output and its totals.
#[derive(Debug, Clone)]
pub struct OutputTail {
    max_lines: usize,
    max_bytes: usize,
    max_rolling_bytes: usize,
    decoder: Utf8StreamDecoder,
    tail_text: String,
    tail_starts_at_line_boundary: bool,
    total_raw_bytes: usize,
    total_decoded_bytes: usize,
    completed_lines: usize,
    total_lines: usize,
    current_line_bytes: usize,
    has_open_line: bool,
    finished: bool,
}

impl Default for OutputTail {
    fn default() -> Self {
        OutputTail::new(DEFAULT_MAX_LINES, DEFAULT_MAX_BYTES)
    }
}

impl OutputTail {
    /// A tracker with the given limits (Pi's bash tool uses the defaults).
    pub fn new(max_lines: usize, max_bytes: usize) -> Self {
        OutputTail {
            max_lines,
            max_bytes,
            max_rolling_bytes: max_bytes.saturating_mul(2).max(1),
            decoder: Utf8StreamDecoder::new(),
            tail_text: String::new(),
            tail_starts_at_line_boundary: true,
            total_raw_bytes: 0,
            total_decoded_bytes: 0,
            completed_lines: 0,
            total_lines: 0,
            current_line_bytes: 0,
            has_open_line: false,
            finished: false,
        }
    }

    /// Adds a chunk of raw output (stdout and stderr merged, in arrival order).
    pub fn push(&mut self, data: &[u8]) -> Result<(), String> {
        if self.finished {
            return Err(FINISHED_ERROR.to_string());
        }
        self.total_raw_bytes = self.total_raw_bytes.saturating_add(data.len());
        let text = self.decoder.decode(data);
        self.append_decoded_text(text.as_str());
        Ok(())
    }

    /// Ends the output: flushes an incomplete trailing character. Calling it again does nothing.
    pub fn finish(&mut self) {
        if self.finished {
            return;
        }
        self.finished = true;
        let text = self.decoder.finish();
        self.append_decoded_text(text.as_str());
    }

    /// Pi's `shouldUseTempFile`: once true, Pi streams the raw output to a temp file, so the full
    /// output can be named in the truncation notice.
    pub fn needs_full_output_file(&self) -> bool {
        self.total_raw_bytes > self.max_bytes
            || self.total_decoded_bytes > self.max_bytes
            || self.total_lines > self.max_lines
    }

    /// Bytes of the output's last line (after its last newline): Pi's `getLastLineBytes`.
    pub fn last_line_bytes(&self) -> usize {
        self.current_line_bytes
    }

    /// Pi's `snapshot`: the tail truncation of the retained text, with the totals of the whole output.
    pub fn snapshot(&self) -> TruncationResult {
        let tail = truncate_tail(self.retained_text(), self.max_lines, self.max_bytes);
        let truncated =
            self.total_lines > self.max_lines || self.total_decoded_bytes > self.max_bytes;
        let truncated_by = if !truncated {
            None
        } else if tail.truncated_by.is_some() {
            tail.truncated_by
        } else if self.total_decoded_bytes > self.max_bytes {
            Some(TruncatedBy::Bytes)
        } else {
            Some(TruncatedBy::Lines)
        };
        TruncationResult {
            content: tail.content,
            truncated,
            truncated_by,
            total_lines: self.total_lines,
            total_bytes: self.total_decoded_bytes,
            output_lines: tail.output_lines,
            output_bytes: tail.output_bytes,
            last_line_partial: tail.last_line_partial,
            first_line_exceeds_limit: tail.first_line_exceeds_limit,
            max_lines: self.max_lines,
            max_bytes: self.max_bytes,
        }
    }

    fn append_decoded_text(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        let bytes = text.len();
        self.total_decoded_bytes = self.total_decoded_bytes.saturating_add(bytes);
        self.tail_text.push_str(text);
        if self.tail_text.len() > self.max_rolling_bytes.saturating_mul(2) {
            self.trim_tail();
        }
        match text.rfind('\n') {
            None => {
                self.current_line_bytes = self.current_line_bytes.saturating_add(bytes);
                self.has_open_line = true;
            }
            Some(last_newline) => {
                let mut newlines: usize = 0;
                for b in text.bytes() {
                    if b == b'\n' {
                        newlines += 1;
                    }
                }
                self.completed_lines = self.completed_lines.saturating_add(newlines);
                self.current_line_bytes = text.len() - (last_newline + 1);
                self.has_open_line = self.current_line_bytes > 0;
            }
        }
        self.total_lines =
            self.completed_lines
                .saturating_add(if self.has_open_line { 1 } else { 0 });
    }

    /// Keeps the last `max_rolling_bytes` bytes, starting on a character boundary, and remembers
    /// whether that start is also the start of a line.
    fn trim_tail(&mut self) {
        let len = self.tail_text.len();
        if len <= self.max_rolling_bytes {
            return;
        }
        let mut start = len - self.max_rolling_bytes;
        while start < len && !self.tail_text.is_char_boundary(start) {
            start += 1;
        }
        if start > 0 {
            self.tail_starts_at_line_boundary =
                self.tail_text.as_bytes().get(start - 1) == Some(&b'\n');
        }
        self.tail_text = self.tail_text.split_off(start);
    }

    /// Pi's `getRetainedText`: the tail without a partial first line, unless that leaves only blank
    /// text, in which case the end of the over-long line is kept.
    fn retained_text(&self) -> &str {
        let clipped = self.snapshot_text();
        if is_js_blank(clipped) {
            self.tail_text.as_str()
        } else {
            clipped
        }
    }

    fn snapshot_text(&self) -> &str {
        if self.tail_starts_at_line_boundary {
            return self.tail_text.as_str();
        }
        match self.tail_text.find('\n') {
            Some(newline) => suffix(self.tail_text.as_str(), newline + 1),
            None => self.tail_text.as_str(),
        }
    }
}
