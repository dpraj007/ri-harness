//! Moves bytes between the child's pipes and the caller until the child is done, then reaps it.
//! Linux only.
//!
//! One thread and one `poll` over every descriptor, rather than a writer thread for stdin: nothing
//! to join, no thread to panic (a thread panic aborts the whole process under Rattle, dialect guide
//! 3.3 and rule 18), and no thread stuck forever in `write` when a grandchild outside the process
//! group keeps the stdin pipe open. Our descriptors stay blocking (making them non-blocking needs
//! the variadic `fcntl`, which rule 4 forbids); a write is never more than PIPE_BUF bytes after
//! poll reported POLLOUT, which Linux guarantees not to block. Reads only follow POLLIN/POLLHUP,
//! when a read returns at once.

use std::ffi::c_int;
use std::time::{Duration, Instant};

use crate::error::OsError;
use crate::ffi;
use crate::spawn::Child;
use crate::sys::{self, Fd, ReadOutcome, Waited, WriteOutcome};
use crate::types::{Exit, OutputSink, Spawn, Stdin, Stream};

/// Longest single wait, so that child exit and `ri_os_keep_running` are noticed promptly.
const TICK_MS: u64 = 50;
const READ_CHUNK: usize = 65536;
/// After a kill, how long to keep reading output that is already in the pipes. Bounded because a
/// process outside the group may hold a pipe open forever.
const DRAIN_LIMIT_MS: u64 = 250;
/// EBADF, reported if poll ever flags one of our descriptors as invalid.
const EBADF: i32 = 9;

struct Pipes<'a> {
    stdin: Option<Fd>,
    input: &'a [u8],
    written: usize,
    stdout: Option<Fd>,
    stderr: Option<Fd>,
}

struct State {
    pid: c_int,
    own_group: bool,
    started: Instant,
    /// Only `Instant::now`/`elapsed` and integer milliseconds are used: Instant arithmetic is not
    /// on the dialect guide's verified list (2.4).
    timeout: Option<Duration>,
    /// Set once the child is reaped.
    waited: Option<Waited>,
    child_exited_after: Option<Duration>,
    killed: bool,
    timed_out: bool,
    aborted: bool,
}

#[derive(Clone, Copy)]
enum Role {
    Out(Stream),
    In,
}

/// An `OutputSink` that drops everything: used while draining after the caller asked to stop.
struct Discard;

impl OutputSink for Discard {
    fn ri_os_output(&mut self, _stream: Stream, _bytes: &[u8]) -> bool {
        true
    }
}

pub(crate) fn pump(child: Child, spawn: &Spawn, sink: &mut dyn OutputSink) -> Result<Exit, OsError> {
    let started = Instant::now();
    let input: &[u8] = match &spawn.stdin {
        Stdin::Null => &[],
        Stdin::Bytes(bytes) => bytes.as_slice(),
    };
    let mut pipes = Pipes { stdin: child.stdin, input, written: 0, stdout: Some(child.stdout), stderr: child.stderr };
    let mut state = State {
        pid: child.pid,
        own_group: spawn.own_process_group,
        started,
        timeout: spawn.timeout,
        waited: None,
        child_exited_after: None,
        killed: false,
        timed_out: false,
        aborted: false,
    };
    if let Err(error) = run_loop(&mut state, &mut pipes, sink) {
        // Never leave the child running or unreaped behind an error.
        kill_child(&mut state);
        if state.waited.is_none() {
            let _ = reap(&mut state, true);
        }
        return Err(error);
    }
    Ok(exit_of(&state))
}

fn run_loop(state: &mut State, pipes: &mut Pipes, sink: &mut dyn OutputSink) -> Result<(), OsError> {
    let mut buffer: Vec<u8> = vec![0u8; READ_CHUNK];
    if pipes.input.is_empty() {
        pipes.stdin = None;
    }
    let mut idle_rounds: u32 = 0;
    loop {
        if state.waited.is_none() {
            reap(state, false)?;
        }
        if state.waited.is_some() {
            // The child is gone; whatever still holds the output pipes is a background process.
            pipes.stdin = None;
            if pipes.stdout.is_none() && pipes.stderr.is_none() {
                return Ok(());
            }
        }
        if expired(state) {
            state.timed_out = true;
            return stop(state, pipes, sink, &mut buffer, true);
        }
        if !sink.ri_os_keep_running() {
            state.aborted = true;
            return stop(state, pipes, sink, &mut buffer, false);
        }
        // With every pipe closed there is nothing for poll to wake on, so a full tick would be a
        // blind sleep. A child that has closed its output is almost always about to exit: look
        // again after a short, growing wait instead.
        let nothing_open: bool = pipes.stdout.is_none() && pipes.stderr.is_none() && pipes.stdin.is_none();
        let wait: c_int = if nothing_open {
            idle_rounds = idle_rounds.saturating_add(1);
            idle_wait_ms(state, idle_rounds)
        } else {
            idle_rounds = 0;
            wait_ms(state)
        };
        if !step(pipes, sink, &mut buffer, wait)? {
            state.aborted = true;
            return stop(state, pipes, sink, &mut buffer, false);
        }
    }
}

/// How long to wait when no pipe is open and the child has not exited yet: 1, 1, 1, 2, 2, 4, 4, 8, 8,
/// 16, 16, 32, 32 ms, then a full tick, and never past the timeout. Each step is at most about half
/// the time already waited, so the exit is noticed without many wake-ups.
fn idle_wait_ms(state: &State, round: u32) -> c_int {
    let backoff: c_int = match round {
        0..=3 => 1,
        4 | 5 => 2,
        6 | 7 => 4,
        8 | 9 => 8,
        10 | 11 => 16,
        12 | 13 => 32,
        _ => TICK_MS as c_int,
    };
    let limit: c_int = wait_ms(state);
    if backoff < limit { backoff } else { limit }
}

/// Kills the child (group), reaps it, and reads what is already in the pipes. The output goes to
/// `sink` only after a timeout; after an abort the caller wants no more.
fn stop(state: &mut State, pipes: &mut Pipes, sink: &mut dyn OutputSink, buffer: &mut Vec<u8>, deliver: bool) -> Result<(), OsError> {
    pipes.stdin = None;
    kill_child(state);
    if state.waited.is_none() {
        // SIGKILL went to the child itself, so this returns promptly.
        reap(state, true)?;
    }
    let drain_started = Instant::now();
    let mut discard = Discard;
    let target: &mut dyn OutputSink = if deliver { sink } else { &mut discard };
    while pipes.stdout.is_some() || pipes.stderr.is_some() {
        let left = DRAIN_LIMIT_MS.saturating_sub(millis(drain_started.elapsed()));
        if left == 0 {
            break;
        }
        if !step(pipes, target, buffer, left as c_int)? {
            break;
        }
    }
    pipes.stdout = None;
    pipes.stderr = None;
    Ok(())
}

/// One poll over the open descriptors and one read or write on each ready one. Returns false if
/// the sink asked to stop.
fn step(pipes: &mut Pipes, sink: &mut dyn OutputSink, buffer: &mut Vec<u8>, timeout_ms: c_int) -> Result<bool, OsError> {
    let mut fds: Vec<ffi::PollFd> = Vec::with_capacity(3);
    let mut roles: Vec<Role> = Vec::with_capacity(3);
    if let Some(fd) = &pipes.stdout {
        fds.push(ffi::PollFd { fd: fd.raw(), events: ffi::POLLIN, revents: 0 });
        roles.push(Role::Out(Stream::Stdout));
    }
    if let Some(fd) = &pipes.stderr {
        fds.push(ffi::PollFd { fd: fd.raw(), events: ffi::POLLIN, revents: 0 });
        roles.push(Role::Out(Stream::Stderr));
    }
    if let Some(fd) = &pipes.stdin {
        fds.push(ffi::PollFd { fd: fd.raw(), events: ffi::POLLOUT, revents: 0 });
        roles.push(Role::In);
    }
    sys::poll(fds.as_mut_slice(), timeout_ms)?;
    for (entry, role) in fds.iter().zip(roles.iter()) {
        let revents = entry.revents;
        if revents == 0 {
            continue;
        }
        if revents & ffi::POLLNVAL != 0 {
            return Err(OsError::Call { call: "poll", errno: EBADF });
        }
        match *role {
            Role::Out(stream) => {
                if !read_into(pipes, stream, sink, buffer)? {
                    return Ok(false);
                }
            }
            Role::In => write_some(pipes, revents)?,
        }
    }
    Ok(true)
}

fn read_into(pipes: &mut Pipes, stream: Stream, sink: &mut dyn OutputSink, buffer: &mut Vec<u8>) -> Result<bool, OsError> {
    let slot: &mut Option<Fd> = match stream {
        Stream::Stdout => &mut pipes.stdout,
        Stream::Stderr => &mut pipes.stderr,
    };
    let outcome = match slot.as_ref() {
        Some(fd) => sys::read(fd, buffer.as_mut_slice())?,
        None => return Ok(true),
    };
    match outcome {
        ReadOutcome::Data(count) => match buffer.as_slice().get(..count) {
            Some(chunk) => Ok(sink.ri_os_output(stream, chunk)),
            None => Err(OsError::Call { call: "read", errno: 0 }),
        },
        ReadOutcome::Eof => {
            *slot = None;
            Ok(true)
        }
        ReadOutcome::Retry => Ok(true),
    }
}

fn write_some(pipes: &mut Pipes, revents: i16) -> Result<(), OsError> {
    if revents & (ffi::POLLERR | ffi::POLLHUP) != 0 {
        // The child closed its stdin (Linux reports POLLERR on a pipe's write end once no reader
        // is left): the rest of the input is not wanted.
        pipes.stdin = None;
        return Ok(());
    }
    let rest: &[u8] = pipes.input.get(pipes.written..).unwrap_or(&[]);
    let length = if rest.len() < ffi::PIPE_BUF { rest.len() } else { ffi::PIPE_BUF };
    let chunk: &[u8] = rest.get(..length).unwrap_or(&[]);
    let outcome = match &pipes.stdin {
        Some(fd) => sys::write(fd, chunk)?,
        None => return Ok(()),
    };
    match outcome {
        WriteOutcome::Wrote(count) => {
            pipes.written = pipes.written.saturating_add(count);
            if pipes.written >= pipes.input.len() {
                pipes.stdin = None; // EOF for the child
            }
        }
        WriteOutcome::ReaderGone => pipes.stdin = None,
        WriteOutcome::Retry => {}
    }
    Ok(())
}

fn reap(state: &mut State, block: bool) -> Result<(), OsError> {
    let waited = sys::wait(state.pid, block)?;
    match waited {
        Waited::Running => {}
        Waited::Status(_) | Waited::Lost => {
            state.waited = Some(waited);
            if !state.killed {
                state.child_exited_after = Some(state.started.elapsed());
            }
        }
    }
    Ok(())
}

/// SIGKILL to the whole group when the child leads one, else (or if that fails) to the child. The
/// fallback is skipped once the child is reaped: its pid may then belong to another process.
fn kill_child(state: &mut State) {
    state.killed = true;
    if state.own_group && sys::kill(-state.pid, ffi::SIGKILL) {
        return;
    }
    if state.waited.is_none() {
        sys::kill(state.pid, ffi::SIGKILL);
    }
}

fn millis(duration: Duration) -> u64 {
    duration.as_millis() as u64
}

fn expired(state: &State) -> bool {
    match state.timeout {
        Some(timeout) => state.started.elapsed() >= timeout,
        None => false,
    }
}

/// How long the next poll may wait: one tick, or less when the timeout is nearer. Rounded up so
/// that we do not spin through the last millisecond.
fn wait_ms(state: &State) -> c_int {
    let ms = match state.timeout {
        Some(timeout) => millis(timeout).saturating_sub(millis(state.started.elapsed())).saturating_add(1),
        None => TICK_MS,
    };
    if ms < TICK_MS { ms as c_int } else { TICK_MS as c_int }
}

fn exit_of(state: &State) -> Exit {
    let (code, signal) = match state.waited {
        Some(Waited::Status(raw)) => decode_status(raw),
        _ => (None, None),
    };
    Exit {
        code,
        signal,
        timed_out: state.timed_out,
        aborted: state.aborted,
        child_exited_after: state.child_exited_after,
        elapsed: state.started.elapsed(),
    }
}

/// Splits a raw wait status (WIFEXITED / WIFSIGNALED from <sys/wait.h>).
fn decode_status(raw: c_int) -> (Option<i32>, Option<i32>) {
    let low = raw & 0x7f;
    if low == 0 {
        (Some((raw >> 8) & 0xff), None)
    } else if low != 0x7f {
        (None, Some(low))
    } else {
        (None, None) // stopped: not reported without WUNTRACED
    }
}
