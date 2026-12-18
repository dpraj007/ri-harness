//! `run`: the one process primitive behind both the bash tool and the curl transport.

use crate::cstr::command_strings;
use crate::error::OsError;
use crate::types::{Exit, OutputSink, Spawn};

/// Runs `spawn` to completion, handing each chunk of output to `sink` as it arrives.
///
/// Returns once the child has been reaped and its output pipes are closed (or, after a kill, after
/// at most 250 ms of draining). If the child exits but a background process keeps the output pipe
/// open, `run` keeps reading until the pipe closes, the timeout expires or the sink stops it, as Pi
/// does. Every string is checked for NUL bytes before anything is started.
pub fn run(spawn: &Spawn, sink: &mut dyn OutputSink) -> Result<Exit, OsError> {
    let strings = command_strings(spawn)?;
    run_checked(spawn, &strings, sink)
}

#[cfg(target_os = "linux")]
fn run_checked(spawn: &Spawn, strings: &crate::cstr::CommandStrings, sink: &mut dyn OutputSink) -> Result<Exit, OsError> {
    let child = crate::spawn::start(spawn, strings)?;
    crate::pump::pump(child, spawn, sink)
}

#[cfg(not(target_os = "linux"))]
fn run_checked(_spawn: &Spawn, _strings: &crate::cstr::CommandStrings, _sink: &mut dyn OutputSink) -> Result<Exit, OsError> {
    Err(OsError::Unsupported("running a child process"))
}
