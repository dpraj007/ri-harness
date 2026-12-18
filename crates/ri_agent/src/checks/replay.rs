//! Replays of Pi's recordings: Ri's requests, output and exit code against Pi's, for every scenario.
//!
//! Substitutions, applied to the expected side only:
//! - the recorded `system` text is replaced by Ri's prompt for the same inputs (the recordings'
//!   `<WORKDIR>` placeholder is used as Ri's working directory, so both sides carry it); the
//!   separate check `replay_system_prompt_matches_pi` ties Ri's prompt to Pi's;
//! - bodies are compared after re-serialising the recorded JSON with `ri_json::to_string`.
//!
//! The tool results and outputs are used verbatim (they contain `<WORKDIR>` where Pi printed the
//! directory, and nothing in Ri rewrites them).

use crate::agent_loop::{AgentConfig, NoObserver, run_agent};
use crate::anthropic::config::{CacheRetention, RequestConfig, Thinking};
use crate::checks::golden::{
    GoldenToolResult, RecordedClient, RecordedTools, RecordingSleeper, expected_bodies,
    recorded_system_text, ri_prompt,
};
use crate::checks::golden_data::{request_template, scenario, scenario_names};
use crate::checks::support::{expect_eq, expect_text};
use crate::print_mode::print_output;
use crate::retry::RetrySettings;
use crate::tool_specs::builtin_tools;
use crate::types::Message;

pub const NAMES: &[&str] = &[
    "replay_scenarios_listed",
    "replay_system_prompt_matches_pi",
    "replay_edit_flow",
    "replay_length_stop",
    "replay_loop_20",
    "replay_multi_tool",
    "replay_one_tool",
    "replay_plain_answer",
    "replay_provider_error",
    "replay_stream_error",
    "replay_tool_error",
];

pub fn run(name: &str) -> Option<Result<(), String>> {
    let result = match name {
        "replay_scenarios_listed" => check_scenarios_listed(),
        "replay_system_prompt_matches_pi" => check_system_prompt_matches_pi(),
        "replay_edit_flow" => replay("edit-flow"),
        "replay_length_stop" => replay("length-stop"),
        "replay_loop_20" => replay("loop-20"),
        "replay_multi_tool" => replay("multi-tool"),
        "replay_one_tool" => replay("one-tool"),
        "replay_plain_answer" => replay("plain-answer"),
        "replay_provider_error" => replay("provider-error"),
        "replay_stream_error" => replay("stream-error"),
        "replay_tool_error" => replay("tool-error"),
        _ => return None,
    };
    Some(result)
}

/// Every recorded scenario has a replay check.
fn check_scenarios_listed() -> Result<(), String> {
    for name in scenario_names() {
        let check = format!("replay_{}", name.replace('-', "_"));
        if !NAMES.contains(&check.as_str()) {
            return Err(format!("scenario {name} has no replay check"));
        }
    }
    expect_eq(
        "number of scenarios",
        &(NAMES.len() - 2),
        &scenario_names().len(),
    )
}

/// Pi's recorded prompt, with its `<docs>` section removed and `pi` mapped to `ri` in the two
/// documented places, is Ri's prompt.
fn check_system_prompt_matches_pi() -> Result<(), String> {
    let pi = recorded_system_text(request_template()).ok_or("the template has no system text")?;
    let start = pi
        .find("\n\n<docs>\n")
        .ok_or("Pi's prompt has no <docs> section")?;
    let end = pi
        .find("\n</docs>")
        .ok_or("Pi's <docs> section is not closed")?
        + "\n</docs>".len();
    let without_docs = format!(
        "{}{}",
        pi.get(..start).unwrap_or(""),
        pi.get(end..).unwrap_or("")
    );
    let mapped = without_docs
        .replacen(
            "running inside pi, a coding agent harness",
            "running inside ri, a coding agent harness",
            1,
        )
        .replacen(
            "inspect PI_* environment variables",
            "inspect RI_* environment variables",
            1,
        );
    let harness_mentions: usize = mapped.matches("running inside ri,").count();
    let mapped_rule: bool = mapped.contains("inspect RI_* environment variables");
    expect_eq(
        "mapping changed two places",
        &(1usize, true),
        &(harness_mentions, mapped_rule),
    )?;
    expect_text("Ri's system prompt", mapped.as_str(), ri_prompt().as_str())
}

/// The configuration the recordings were made with: `max_tokens` 32000, thinking off.
pub fn faux_config() -> AgentConfig {
    let mut request = RequestConfig::new("claude-faux-1", ri_prompt().as_str());
    request.max_tokens = 32000;
    request.thinking = Thinking::Disabled;
    request.cache = CacheRetention::Short;
    AgentConfig {
        request,
        tools: builtin_tools(),
        retry: RetrySettings::default(),
    }
}

fn replay(name: &str) -> Result<(), String> {
    let recorded = scenario(name).ok_or(format!("no recording named {name}"))?;
    let config = faux_config();
    let mut client = RecordedClient::new(&recorded);
    let mut tools = RecordedTools::new(&recorded);
    let mut sleeper = RecordingSleeper::default();
    let result = run_agent(
        &config,
        recorded.prompt,
        &mut client,
        &mut tools,
        &mut sleeper,
        &mut NoObserver,
    );

    let expected = expected_bodies(
        request_template(),
        &recorded,
        config.request.system_prompt.as_str(),
    )?;
    expect_eq("number of requests", &expected.len(), &client.bodies.len())?;
    expect_eq(
        "request count reported",
        &expected.len(),
        &result.request_count,
    )?;
    for (index, (want, got)) in expected.iter().zip(client.bodies.iter()).enumerate() {
        expect_text(
            format!("request {}", index + 1).as_str(),
            want.as_str(),
            got.as_str(),
        )?;
    }
    if let Some(problem) = tools.problems.first() {
        return Err(problem.clone());
    }
    expect_eq(
        "recorded tool results left over",
        &0usize,
        &tools.remaining(),
    )?;
    expect_eq("sleeps", &Vec::<u64>::new(), &sleeper.delays)?;

    // Every tool result in the transcript, including those Ri made itself (the Length case), is Pi's.
    let produced: Vec<(String, String, bool)> = result
        .messages
        .iter()
        .filter_map(|m: &Message| match m {
            Message::ToolResult(r) => Some((r.tool_call_id.clone(), r.text.clone(), r.is_error)),
            _ => None,
        })
        .collect();
    let wanted: Vec<(String, String, bool)> = recorded
        .tool_results
        .iter()
        .map(|r: &GoldenToolResult| (r.id.to_string(), r.text.to_string(), r.is_error))
        .collect();
    expect_eq(
        format!("{}: tool results", recorded.name).as_str(),
        &wanted,
        &produced,
    )?;

    let output = print_output(result.messages.as_slice());
    expect_text("stdout", recorded.stdout, output.stdout.as_str())?;
    expect_text("stderr", recorded.stderr, output.stderr.as_str())?;
    expect_eq("exit code", &recorded.exit_code, &output.exit_code)
}
