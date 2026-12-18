//! Timeouts, process groups and background processes that outlive the shell.
//!
//! Bounds are generous (seconds, for sub-second timeouts) because the same checks run on x86-64
//! under QEMU, where bash takes a few hundred milliseconds to start. The lower bounds are exact.

use std::time::Duration;

use crate::checks::streams::bounded;
use crate::checks::support::{capture, describe, elapsed_ms, expect_code, expect_text, process_state, shell, text};
use crate::shell_exit_code;

pub(crate) fn timeout_kills_promptly() -> Result<(), String> {
    let (exit, _) = capture(&shell("sleep 30", Some(300)))?;
    if !exit.timed_out || exit.aborted {
        return Err(format!("expected timed_out; {}", describe(&exit)));
    }
    expect_code(&exit, None, Some(9))?;
    if shell_exit_code(&exit) != Some(137) {
        return Err(format!("shell_exit_code: expected Some(137), got {:?}", shell_exit_code(&exit)));
    }
    if elapsed_ms(&exit) < 300 {
        return Err(format!("killed before the timeout: {}", describe(&exit)));
    }
    bounded("300 ms timeout", elapsed_ms(&exit), 2_000)
}

/// `sleep 30 &` is a grandchild in the shell's process group: the group kill must reach it.
pub(crate) fn timeout_kills_grandchildren() -> Result<(), String> {
    let (exit, out) = capture(&shell("sleep 30 & echo $!; sleep 30", Some(500)))?;
    if !exit.timed_out {
        return Err(format!("expected timed_out; {}", describe(&exit)));
    }
    bounded("500 ms timeout with a grandchild", elapsed_ms(&exit), 3_000)?;
    let printed = text(out.stdout.as_slice());
    let pid: u32 = match printed.trim().parse::<u32>() {
        Ok(pid) => pid,
        Err(_) => return Err(format!("expected the background pid, got {printed:?}")),
    };
    // Dead means gone, or a zombie: in a container nobody may reap the orphan.
    for _ in 0..40 {
        match process_state(pid) {
            None | Some('Z') | Some('X') => return Ok(()),
            Some(_) => std::thread::sleep(Duration::from_millis(50)),
        }
    }
    Err(format!("grandchild {pid} still alive in state {:?}", process_state(pid)))
}

/// Pi: "The shell exited with code X after Y seconds, but background processes it started kept
/// writing output until the timeout." The pipe stays open after the shell exits; output written
/// later is still delivered, and the shell's own exit is reported.
pub(crate) fn background_holds_pipe_until_timeout() -> Result<(), String> {
    let command = "(sleep 0.3; echo late; sleep 30) & echo early; exit 5";
    let (exit, out) = capture(&shell(command, Some(2_000)))?;
    expect_text("output", out.stdout.as_slice(), "early\nlate\n")?;
    if !exit.timed_out {
        return Err(format!("expected timed_out; {}", describe(&exit)));
    }
    expect_code(&exit, Some(5), None)?;
    let exited_ms = match exit.child_exited_after {
        Some(after) => after.as_millis() as u64,
        None => return Err(format!("shell exit not recorded; {}", describe(&exit))),
    };
    if exited_ms >= 1_500 || elapsed_ms(&exit) < 2_000 {
        return Err(format!("expected shell exit well before the 2 s timeout; {}", describe(&exit)));
    }
    bounded("2 s timeout", elapsed_ms(&exit), 5_000)
}

/// Without a timeout, a background process holding the pipe is waited for (Pi does the same).
pub(crate) fn background_waited_for_without_timeout() -> Result<(), String> {
    let (exit, out) = capture(&shell("(sleep 0.4; echo late) & echo early", None))?;
    expect_text("output", out.stdout.as_slice(), "early\nlate\n")?;
    expect_code(&exit, Some(0), None)?;
    if exit.timed_out || elapsed_ms(&exit) < 400 {
        return Err(format!("expected to wait for the background writer; {}", describe(&exit)));
    }
    Ok(())
}
