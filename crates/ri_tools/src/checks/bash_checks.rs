//! The `bash` tool running real commands: ports of Pi's bash cases in `tools.test.ts` (MIT, Copyright
//! (c) 2026 Earendil Inc.). Linux only.

use std::time::Instant;

use ri_json::Json;

use crate::checks::support::{
    TempDir, expect_contains, expect_outcome, full_output_path, object, remove_full_output, short, with_temp_dir,
};
use crate::{Interrupt, ToolContext, ToolOutcome, bash_tool_interruptible, run_tool};

fn bash(context: &ToolContext, command: &str, timeout: Option<&str>) -> ToolOutcome {
    let mut members: Vec<(&str, Json)> = vec![("command", Json::string(command))];
    if let Some(timeout) = timeout {
        members.push(("timeout", Json::Number(timeout.to_string())));
    }
    run_tool(context, "bash", &object(members.as_slice()))
}

pub(crate) fn bash_output_and_exit_codes() -> Result<(), String> {
    with_temp_dir("bash-basic", |dir: &TempDir| {
        let context = dir.context();
        expect_outcome("echo", &bash(&context, "echo 'test output'", None), "test output\n", false)?;
        expect_outcome("exit 3", &bash(&context, "echo out; exit 3", None), "out\n\n\nCommand exited with code 3", true)?;
        expect_outcome("no output", &bash(&context, "true", None), "(no output)", false)?;
        expect_outcome("no output, failing", &bash(&context, "exit 2", None), "(no output)\n\nCommand exited with code 2", true)?;
        let merged = bash(&context, "echo out; echo err 1>&2; echo out2", None);
        expect_outcome("stderr merged", &merged, "out\nerr\nout2\n", false)?;
        let killed = bash(&context, "printf 'before-kill\\n'; kill -KILL $$", None);
        expect_outcome("SIGKILL", &killed, "before-kill\n\n\nCommand exited with code 137", true)?;
        let terminated = bash(&context, "printf 'before-kill\\n'; kill -TERM $$", None);
        expect_outcome("SIGTERM", &terminated, "before-kill\n\n\nCommand exited with code 143", true)?;
        expect_outcome("invalid UTF-8", &bash(&context, "printf 'a\\377b'", None), "a\u{FFFD}b", false)?;
        expect_outcome("runs in cwd", &bash(&context, "pwd", None), format!("{}\n", dir.text()).as_str(), false)?;
        expect_outcome("stdin is empty", &bash(&context, "cat", None), "(no output)", false)
    })
}

/// The child gets exactly `ToolContext::env`.
pub(crate) fn bash_environment_is_exact() -> Result<(), String> {
    with_temp_dir("bash-env", |dir: &TempDir| {
        let mut context = dir.context();
        context.env = vec![
            ("PATH".to_string(), "/usr/local/bin:/usr/bin:/bin".to_string()),
            ("RI_TEST_VAR".to_string(), "from-context".to_string()),
        ];
        let outcome = bash(&context, "echo \"$RI_TEST_VAR ${HOME-unset}\"", None);
        expect_outcome("env", &outcome, "from-context unset\n", false)
    })
}

pub(crate) fn bash_timeouts() -> Result<(), String> {
    with_temp_dir("bash-timeout", |dir: &TempDir| {
        let context = dir.context();
        let started = Instant::now();
        let outcome = bash(&context, "sleep 5", Some("0.3"));
        expect_outcome("timeout", &outcome, "Command timed out after 0.3 seconds", true)?;
        let outcome = bash(&context, "echo partial; sleep 5", Some("0.25"));
        expect_outcome("timeout with output", &outcome, "partial\n\n\nCommand timed out after 0.25 seconds", true)?;
        let outcome = bash(&context, "echo started; sleep 5 & exit 4", Some("1"));
        let prefix = "started\n\n\nCommand timed out after 1 seconds. The shell exited with code 4 after ";
        let suffix = " seconds, but background processes it started kept writing output until the timeout.";
        if !outcome.is_error || !outcome.text.starts_with(prefix) || !outcome.text.ends_with(suffix) {
            return Err(format!("background timeout: got {:?}", outcome.text));
        }
        let elapsed = started.elapsed().as_millis();
        if elapsed > 4000 {
            return Err(format!("timeouts took {elapsed} ms: a command was not killed"));
        }
        Ok(())
    })
}

/// Output over the limit goes to a private temp file named in the notice, holding all of it.
pub(crate) fn bash_full_output_file() -> Result<(), String> {
    with_temp_dir("bash-spill", |dir: &TempDir| {
        let context = dir.context();
        let outcome = bash(&context, "seq 3000", None);
        let checked = check_spill(&outcome, "[Showing lines 1001-3000 of 3000. Full output: ", seq_text(3000).as_bytes());
        remove_full_output(outcome.text.as_str());
        checked?;
        if !outcome.text.starts_with("1001\n1002\n") {
            return Err(format!("seq 3000: wrong tail {:?}", short(outcome.text.as_str())));
        }
        let outcome = bash(&context, "head -c 100000 /dev/zero | tr '\\0' 'a'", None);
        let expected: Vec<u8> = vec![b'a'; 100_000];
        let notice = "\n\n[Showing last 50.0KB of line 1 (line is 97.7KB). Full output: ";
        let checked = check_spill(&outcome, notice, expected.as_slice());
        remove_full_output(outcome.text.as_str());
        checked?;
        let outcome = bash(&context, "seq 3000; exit 1", None);
        let checked = check_spill(&outcome, "of 3000. Full output: ", seq_text(3000).as_bytes());
        remove_full_output(outcome.text.as_str());
        checked?;
        expect_contains("exit after spill", &outcome, "]\n\nCommand exited with code 1", true)?;
        let small = bash(&context, "seq 100", None);
        if small.text.contains("Full output") {
            return Err("short output named a full output file".to_string());
        }
        Ok(())
    })
}

fn seq_text(count: usize) -> String {
    let mut text = String::new();
    for i in 1..=count {
        text.push_str(format!("{i}\n").as_str());
    }
    text
}

fn check_spill(outcome: &ToolOutcome, notice: &str, full: &[u8]) -> Result<(), String> {
    if !outcome.text.contains(notice) {
        return Err(format!("expected notice {notice:?} in {:?}", short(outcome.text.as_str())));
    }
    let Some(path) = full_output_path(outcome.text.as_str()) else {
        return Err("no full output path".to_string());
    };
    let name = path.rsplit('/').next().unwrap_or("");
    if !name.starts_with("ri-bash-") || !name.ends_with(".log") {
        return Err(format!("unexpected spill file name {path}"));
    }
    match std::fs::read(path.as_str()) {
        Ok(bytes) if bytes.as_slice() == full => Ok(()),
        Ok(bytes) => Err(format!("{path}: {} bytes, expected {}", bytes.len(), full.len())),
        Err(error) => Err(format!("{path}: {error}")),
    }
}

/// An `Interrupt` that fires after `polls` polls.
struct InterruptAfter {
    polls: u32,
}

impl Interrupt for InterruptAfter {
    fn ri_tools_interrupted(&mut self) -> bool {
        if self.polls == 0 {
            return true;
        }
        self.polls -= 1;
        false
    }
}

pub(crate) fn bash_interrupt_aborts() -> Result<(), String> {
    with_temp_dir("bash-abort", |dir: &TempDir| {
        let context = dir.context();
        let marker = dir.join("marker");
        let arguments = object(&[("command", Json::string(format!("touch '{marker}'").as_str()))]);
        let outcome = bash_tool_interruptible(&context, &arguments, &mut InterruptAfter { polls: 0 });
        expect_outcome("aborted before start", &outcome, "Command aborted", true)?;
        if crate::checks::support::exists(marker.as_str()) {
            return Err("an aborted command ran".to_string());
        }
        let started = Instant::now();
        let arguments = object(&[("command", Json::string("echo begun; sleep 5"))]);
        let outcome = bash_tool_interruptible(&context, &arguments, &mut InterruptAfter { polls: 6 });
        expect_outcome("aborted while running", &outcome, "begun\n\n\nCommand aborted", true)?;
        let elapsed = started.elapsed().as_millis();
        if elapsed > 3000 {
            return Err(format!("abort took {elapsed} ms"));
        }
        Ok(())
    })
}
