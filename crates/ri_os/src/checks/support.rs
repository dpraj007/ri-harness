//! Helpers shared by the Linux checks.

use std::time::Duration;

use crate::{Capture, Exit, OutputSink, Spawn, Stream, inherited_env, run, shell_command};

/// Output kept per stream by `capture`: more than any check produces except the 10 MB one, which
/// uses its own sink.
const CAPTURE_CAP: usize = 4 << 20;

/// `<shell> -c <command>` with the inherited environment, merged output and its own group.
pub(crate) fn shell(command: &str, timeout_ms: Option<u64>) -> Spawn {
    let mut spawn = shell_command(command, inherited_env(), None);
    if let Some(ms) = timeout_ms {
        spawn.timeout = Some(Duration::from_millis(ms));
    }
    spawn
}

/// A program with the inherited environment, separate stderr and no timeout.
pub(crate) fn program(name: &str, args: &[&str]) -> Spawn {
    let mut spawn = Spawn::new(name);
    spawn.args = args.iter().map(|arg: &&str| arg.to_string()).collect();
    spawn.env = inherited_env();
    spawn
}

/// Runs `spawn` and keeps its output.
pub(crate) fn capture(spawn: &Spawn) -> Result<(Exit, Capture), String> {
    let mut sink = Capture::new(CAPTURE_CAP);
    match run(spawn, &mut sink) {
        Ok(exit) => Ok((exit, sink)),
        Err(error) => Err(format!("run({}) failed: {error}", spawn.program)),
    }
}

pub(crate) fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

pub(crate) fn expect_text(what: &str, actual: &[u8], expected: &str) -> Result<(), String> {
    if actual == expected.as_bytes() {
        Ok(())
    } else {
        Err(format!("{what}: expected {expected:?}, got {:?}", text(actual)))
    }
}

pub(crate) fn expect_code(exit: &Exit, code: Option<i32>, signal: Option<i32>) -> Result<(), String> {
    if exit.code == code && exit.signal == signal {
        Ok(())
    } else {
        Err(format!("expected code {code:?} signal {signal:?}, got {}", describe(exit)))
    }
}

pub(crate) fn describe(exit: &Exit) -> String {
    format!(
        "code {:?} signal {:?} timed_out {} aborted {} child_exited_after_ms {:?} elapsed_ms {}",
        exit.code,
        exit.signal,
        exit.timed_out,
        exit.aborted,
        exit.child_exited_after.map(|d: Duration| d.as_millis() as u64),
        exit.elapsed.as_millis() as u64,
    )
}

pub(crate) fn elapsed_ms(exit: &Exit) -> u64 {
    exit.elapsed.as_millis() as u64
}

/// Number of open descriptors of this process.
pub(crate) fn fd_count() -> Result<usize, String> {
    match std::fs::read_dir("/proc/self/fd") {
        Ok(entries) => Ok(entries.count()),
        Err(error) => Err(format!("cannot list /proc/self/fd: {error}")),
    }
}

/// Descriptors of this process, 3 and up, that lack close-on-exec (flags in /proc/self/fdinfo are
/// octal; O_CLOEXEC is 0o2000000). These are inherited by every child, whoever opened them.
pub(crate) fn inheritable_fd_count() -> Result<usize, String> {
    let entries = std::fs::read_dir("/proc/self/fdinfo").map_err(|error: std::io::Error| format!("fdinfo: {error}"))?;
    let mut count = 0usize;
    for entry in entries.flatten() {
        let name = entry.file_name().into_encoded_bytes();
        let Ok(number) = String::from_utf8(name).unwrap_or_default().parse::<u32>() else { continue };
        if number < 3 {
            continue;
        }
        let Ok(info) = std::fs::read_to_string(entry.path()) else { continue };
        for line in info.lines() {
            if let Some(flags) = line.strip_prefix("flags:")
                && let Ok(value) = u32::from_str_radix(flags.trim(), 8)
                && value & 0o2000000 == 0
            {
                count += 1;
            }
        }
    }
    Ok(count)
}

/// The state letter of /proc/<pid>/stat, or None if the process is gone.
pub(crate) fn process_state(pid: u32) -> Option<char> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let (_, after) = stat.rsplit_once(')')?;
    after.trim_start().chars().next()
}

/// Checks that each byte equals the cycling `pattern`, counting as it goes, so that 10 MB is
/// verified without being stored.
pub(crate) struct PatternSink {
    pub pattern: Vec<u8>,
    pub seen: u64,
    pub first_mismatch: Option<u64>,
}

impl OutputSink for PatternSink {
    fn ri_os_output(&mut self, _stream: Stream, bytes: &[u8]) -> bool {
        let period = self.pattern.len() as u64;
        for byte in bytes {
            let index = (self.seen % period) as usize;
            let expected: Option<&u8> = self.pattern.get(index);
            if self.first_mismatch.is_none() && expected != Some(byte) {
                self.first_mismatch = Some(self.seen);
            }
            self.seen += 1;
        }
        true
    }
}

/// Bytes that are not all alike, so that loss or reordering shows.
pub(crate) fn test_bytes(length: usize) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::with_capacity(length);
    for index in 0..length {
        out.push(((index * 31 + index / 251) % 256) as u8);
    }
    out
}
