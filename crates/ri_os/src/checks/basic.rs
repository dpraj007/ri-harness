//! Exit codes, signals, stream routing, environment and spawn errors.

use crate::checks::support::{capture, expect_code, expect_text, program, shell};
use crate::{shell_exit_code, shell_program};

pub(crate) fn exit_code_and_output() -> Result<(), String> {
    let (exit, out) = capture(&shell("echo hi; exit 3", None))?;
    expect_text("output", out.stdout.as_slice(), "hi\n")?;
    expect_code(&exit, Some(3), None)?;
    if shell_exit_code(&exit) != Some(3) || exit.timed_out || exit.aborted {
        return Err(format!("shell_exit_code {:?}, timed_out {}, aborted {}", shell_exit_code(&exit), exit.timed_out, exit.aborted));
    }
    Ok(())
}

pub(crate) fn stderr_merged_in_order() -> Result<(), String> {
    let (exit, out) = capture(&shell("echo a; echo b >&2; echo c; echo d >&2", None))?;
    expect_text("merged output", out.stdout.as_slice(), "a\nb\nc\nd\n")?;
    expect_text("stderr stream", out.stderr.as_slice(), "")?;
    expect_code(&exit, Some(0), None)
}

pub(crate) fn stderr_separate_when_not_merged() -> Result<(), String> {
    let mut spawn = shell("echo out; echo err >&2; exit 1", None);
    spawn.merge_stderr = false;
    let (exit, out) = capture(&spawn)?;
    expect_text("stdout", out.stdout.as_slice(), "out\n")?;
    expect_text("stderr", out.stderr.as_slice(), "err\n")?;
    expect_code(&exit, Some(1), None)
}

pub(crate) fn signal_reports_128_plus() -> Result<(), String> {
    let (exit, _) = capture(&shell("kill -TERM $$", None))?;
    expect_code(&exit, None, Some(15))?;
    match shell_exit_code(&exit) {
        Some(143) => Ok(()),
        other => Err(format!("shell_exit_code: expected Some(143), got {other:?}")),
    }
}

pub(crate) fn program_not_found() -> Result<(), String> {
    let spawn = program("ri-os-check-no-such-program", &[]);
    match crate::run(&spawn, &mut crate::Capture::new(0)) {
        Err(error) => {
            let message = error.to_string();
            if !error.is_not_found() || error.errno() != Some(2) {
                return Err(format!("expected not-found (errno 2), got: {message}"));
            }
            if message.contains("ri-os-check-no-such-program") && message.contains("errno 2") {
                Ok(())
            } else {
                Err(format!("message lacks the program or errno: {message}"))
            }
        }
        Ok(exit) => Err(format!("expected an error, got an exit: code {:?}", exit.code)),
    }
}

pub(crate) fn env_passed_exactly() -> Result<(), String> {
    let mut spawn = program("env", &[]);
    spawn.env = vec![
        ("RI_A".to_string(), "1".to_string()),
        ("RI_B".to_string(), "two words".to_string()),
        ("RI_EMPTY".to_string(), String::new()),
    ];
    let (exit, out) = capture(&spawn)?;
    expect_text("env output", out.stdout.as_slice(), "RI_A=1\nRI_B=two words\nRI_EMPTY=\n")?;
    expect_code(&exit, Some(0), None)
}

/// With SIGPIPE at its default, `yes` dies of it (status 141) instead of printing "Broken pipe".
pub(crate) fn sigpipe_default_in_child() -> Result<(), String> {
    let (exit, out) = capture(&shell("yes | head -1; echo \"${PIPESTATUS[@]}\"", None))?;
    expect_text("output", out.stdout.as_slice(), "y\n141 0\n")?;
    expect_code(&exit, Some(0), None)
}

pub(crate) fn shell_is_bash() -> Result<(), String> {
    let shell = shell_program();
    if shell == "/bin/bash" || shell == "bash" {
        Ok(())
    } else {
        Err(format!("expected /bin/bash or bash, got {shell}"))
    }
}
