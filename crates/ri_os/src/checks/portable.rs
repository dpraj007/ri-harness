//! Checks that run on every platform.

use crate::{OsError, Spawn, now_unix_millis, temp_dir};

/// 2020-09-13 in Unix milliseconds.
const PAST_MILLIS: u64 = 1_600_000_000_000;

pub(crate) fn now_unix_millis_is_recent() -> Result<(), String> {
    let now = now_unix_millis();
    if now > PAST_MILLIS { Ok(()) } else { Err(format!("now_unix_millis() = {now}")) }
}

pub(crate) fn temp_dir_exists() -> Result<(), String> {
    let dir = temp_dir();
    if dir.is_dir() { Ok(()) } else { Err(format!("temp_dir() {} is not a directory", dir.display())) }
}

pub(crate) fn nul_bytes_rejected() -> Result<(), String> {
    let base = Spawn::new("echo");
    let mut cases: Vec<(&str, Spawn)> = Vec::new();
    let mut bad_program = base.clone();
    bad_program.program = "ec\0ho".to_string();
    cases.push(("program", bad_program));
    let mut bad_arg = base.clone();
    bad_arg.args = vec!["ok".to_string(), "b\0d".to_string()];
    cases.push(("argument", bad_arg));
    let mut bad_key = base.clone();
    bad_key.env = vec![("K\0".to_string(), "v".to_string())];
    cases.push(("env key", bad_key));
    let mut bad_value = base.clone();
    bad_value.env = vec![("K".to_string(), "v\0".to_string())];
    cases.push(("env value", bad_value));
    let mut bad_equals = base;
    bad_equals.env = vec![("A=B".to_string(), "v".to_string())];
    cases.push(("env key with '='", bad_equals));
    for (what, spawn) in cases.iter() {
        match crate::run(spawn, &mut crate::Capture::new(0)) {
            Err(OsError::InvalidInput(_)) => {}
            Err(other) => return Err(format!("{what}: expected InvalidInput, got {other}")),
            Ok(_) => return Err(format!("{what}: a string with a NUL byte was accepted")),
        }
    }
    Ok(())
}

/// Off Linux, `run` validates its input and then reports that it cannot spawn.
#[cfg(not(target_os = "linux"))]
pub(crate) fn run_reports_unsupported() -> Result<(), String> {
    match crate::run(&Spawn::new("echo"), &mut crate::Capture::new(0)) {
        Err(OsError::Unsupported(what)) => {
            let message = OsError::Unsupported(what).to_string();
            if message.contains("not supported on this platform") {
                Ok(())
            } else {
                Err(format!("unclear message: {message}"))
            }
        }
        Err(other) => Err(format!("expected Unsupported, got {other}")),
        Ok(_) => Err("run succeeded off Linux".to_string()),
    }
}

/// Stands in for the Linux-only process checks, which cannot run here. Passing it means "skipped".
#[cfg(not(target_os = "linux"))]
pub(crate) fn linux_only_checks_skipped() -> Result<(), String> {
    Ok(())
}
