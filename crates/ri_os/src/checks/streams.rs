//! Volume, stdin, and stopping from the sink.

use std::time::Instant;

use crate::checks::support::{PatternSink, capture, describe, elapsed_ms, expect_code, expect_text, program, shell, test_bytes};
use crate::{OutputSink, Stdin, Stream, run};

const TEN_MB: u64 = 10 * 1024 * 1024;
const ONE_MB: usize = 1024 * 1024;

pub(crate) fn large_output_streamed() -> Result<(), String> {
    let spawn = shell(format!("yes abcdefghi | head -c {TEN_MB}").as_str(), None);
    let mut sink = PatternSink { pattern: b"abcdefghi\n".to_vec(), seen: 0, first_mismatch: None };
    let exit = run(&spawn, &mut sink).map_err(|error: crate::OsError| error.to_string())?;
    if sink.seen != TEN_MB {
        return Err(format!("expected {TEN_MB} bytes, got {}", sink.seen));
    }
    if let Some(offset) = sink.first_mismatch {
        return Err(format!("output differs from the pattern at byte {offset}"));
    }
    expect_code(&exit, Some(0), None)
}

pub(crate) fn stdin_round_trip_through_cat() -> Result<(), String> {
    let data = test_bytes(ONE_MB);
    let mut spawn = program("cat", &[]);
    spawn.stdin = Stdin::Bytes(data.clone());
    let (exit, out) = capture(&spawn)?;
    compare_bytes("cat stdout", out.stdout.as_slice(), data.as_slice())?;
    expect_code(&exit, Some(0), None)
}

/// The child writes more than a pipe buffer to both stdout and stderr while still reading stdin.
pub(crate) fn stdin_while_both_outputs_fill() -> Result<(), String> {
    let data = test_bytes(ONE_MB);
    let mut spawn = shell("tee /dev/stderr", None);
    spawn.merge_stderr = false;
    spawn.stdin = Stdin::Bytes(data.clone());
    let (exit, out) = capture(&spawn)?;
    compare_bytes("stdout", out.stdout.as_slice(), data.as_slice())?;
    compare_bytes("stderr", out.stderr.as_slice(), data.as_slice())?;
    expect_code(&exit, Some(0), None)
}

pub(crate) fn stdin_null_is_eof() -> Result<(), String> {
    let (exit, out) = capture(&shell("wc -c; cat; echo done", Some(10_000)))?;
    expect_text("output", out.stdout.as_slice(), "0\ndone\n")?;
    expect_code(&exit, Some(0), None)?;
    if exit.timed_out { Err("timed out waiting for EOF on stdin".to_string()) } else { Ok(()) }
}

/// A child that does not read its stdin at all: the unread input must not block or leak.
pub(crate) fn unread_stdin_is_dropped() -> Result<(), String> {
    let mut spawn = shell("exit 0", Some(10_000));
    spawn.stdin = Stdin::Bytes(test_bytes(ONE_MB));
    let (exit, _) = capture(&spawn)?;
    expect_code(&exit, Some(0), None)?;
    if exit.timed_out { Err("timed out".to_string()) } else { Ok(()) }
}

struct StopAfterFirst {
    chunks: u32,
}

impl OutputSink for StopAfterFirst {
    fn ri_os_output(&mut self, _stream: Stream, _bytes: &[u8]) -> bool {
        self.chunks += 1;
        false
    }
}

pub(crate) fn sink_false_stops_child() -> Result<(), String> {
    let spawn = shell("yes", None);
    let mut sink = StopAfterFirst { chunks: 0 };
    let exit = run(&spawn, &mut sink).map_err(|error: crate::OsError| error.to_string())?;
    if !exit.aborted || exit.timed_out || sink.chunks != 1 {
        return Err(format!("expected aborted after 1 chunk, got {} chunks; {}", sink.chunks, describe(&exit)));
    }
    expect_code(&exit, None, Some(9))?;
    bounded("stop", elapsed_ms(&exit), 5_000)
}

struct AbortAfter {
    started: Instant,
    after_ms: u64,
}

impl OutputSink for AbortAfter {
    fn ri_os_output(&mut self, _stream: Stream, _bytes: &[u8]) -> bool {
        true
    }

    fn ri_os_keep_running(&mut self) -> bool {
        (self.started.elapsed().as_millis() as u64) < self.after_ms
    }
}

/// Ctrl-C path: no output arrives, yet the abort poll stops the child.
pub(crate) fn keep_running_false_aborts() -> Result<(), String> {
    let spawn = shell("sleep 30", None);
    let mut sink = AbortAfter { started: Instant::now(), after_ms: 200 };
    let exit = run(&spawn, &mut sink).map_err(|error: crate::OsError| error.to_string())?;
    if !exit.aborted || exit.timed_out {
        return Err(format!("expected aborted; {}", describe(&exit)));
    }
    expect_code(&exit, None, Some(9))?;
    bounded("abort", elapsed_ms(&exit), 5_000)
}

fn compare_bytes(what: &str, actual: &[u8], expected: &[u8]) -> Result<(), String> {
    if actual == expected {
        return Ok(());
    }
    let mut first = 0usize;
    while first < actual.len() && first < expected.len() {
        let left: Option<&u8> = actual.get(first);
        let right: Option<&u8> = expected.get(first);
        if left != right {
            break;
        }
        first += 1;
    }
    Err(format!("{what}: {} bytes, expected {}; first difference at {first}", actual.len(), expected.len()))
}

/// Generous upper bounds: these run under QEMU for x86-64 too, where spawning is slow.
pub(crate) fn bounded(what: &str, elapsed: u64, limit: u64) -> Result<(), String> {
    if elapsed <= limit { Ok(()) } else { Err(format!("{what} took {elapsed} ms, limit {limit} ms")) }
}
