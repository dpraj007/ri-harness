//! Replays at tool level every tool call Pi 1.10.0 executed in the faux-server recordings
//! (`replay_data.rs`): each scenario's files are prepared in a temp directory, the calls run in order
//! through `run_tool`, and each result must equal the recorded `tool_result` exactly (with
//! `<WORKDIR>` standing for the directory). Then the files must be as the scenario expects.
//! `length-stop` has no executed call (the agent loop answers its truncated call), so only its
//! expected absent file is checked.

use crate::checks::replay_data::{ReplayScenario, scenarios};
use crate::checks::support::{TempDir, expect_file, exists, json, put, with_temp_dir};
use crate::run_tool;

pub(crate) fn replay_recordings() -> Result<(), String> {
    let all = scenarios();
    let mut replayed: usize = 0;
    for scenario in &all {
        with_temp_dir(scenario.name, |dir: &TempDir| replay(scenario, dir))?;
        replayed += scenario.calls.len();
    }
    // 1 + 2 + 4 + 3 + 0 + 20 calls.
    if replayed != 30 {
        return Err(format!("expected 30 recorded calls, replayed {replayed}"));
    }
    Ok(())
}

fn replay(scenario: &ReplayScenario, dir: &TempDir) -> Result<(), String> {
    for file in scenario.files {
        put(dir.join(file.path).as_str(), file.content.as_bytes())?;
    }
    let context = dir.context();
    let workdir = dir.text();
    for call in scenario.calls {
        let arguments = json(call.arguments)?;
        let outcome = run_tool(&context, call.tool, &arguments);
        let expected = call.text.replace("<WORKDIR>", workdir.as_str());
        if outcome.text != expected || outcome.is_error != call.is_error {
            return Err(format!(
                "{} {} {}: expected is_error={} {:?}, got is_error={} {:?}",
                scenario.name, call.id, call.tool, call.is_error, expected, outcome.is_error, outcome.text
            ));
        }
    }
    for file in scenario.expected_files {
        expect_file(dir.join(file.path).as_str(), file.content.as_bytes())
            .map_err(|e: String| format!("{}: {e}", scenario.name))?;
    }
    for path in scenario.absent_files {
        if exists(dir.join(path).as_str()) {
            return Err(format!("{}: {path} should not exist", scenario.name));
        }
    }
    Ok(())
}
