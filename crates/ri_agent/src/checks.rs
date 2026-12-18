//! Checks for this crate, written as plain functions so that both `cargo test` and the Rattle-built
//! `ri_selftest` binary can run them. Rattle has no test command, so `#[test]` alone is not enough.
//!
//! To add a check: write `fn check_x() -> Result<(), String>` in the submodule for its area, add its
//! name to that submodule's `NAMES` and `run`, and add the name to `NAMES` here. The check
//! `checks_names_complete` fails if a submodule name is missing here.

mod agent;
mod golden;
mod golden_data;
mod js;
mod replay;
mod request;
mod response;
mod stream;
mod support;
mod validation;

/// The name of every check, in the order they should run.
pub const NAMES: &[&str] = &[
    "checks_names_complete",
    // replay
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
    // stream
    "stream_stop_reason_mapping",
    "stream_refusal_message",
    "stream_tool_arguments_valid",
    "stream_tool_argument_errors",
    "stream_thinking_and_redacted",
    "stream_error_event",
    "stream_ended_early",
    "stream_bad_event_data",
    "stream_ping_and_unknown_events_ignored",
    "stream_usage",
    "stream_text_observer",
    // request
    "request_thinking_blocks_replayed",
    "request_cache_control_one_message",
    "request_cache_control_two_messages",
    "request_cache_control_many_messages",
    "request_cache_retention_settings",
    "request_orphaned_tool_calls",
    "request_dropped_error_messages",
    "request_blank_text_dropped",
    "request_thinking_settings",
    "request_default_max_tokens",
    "request_tools_and_system",
    "request_long_conversation",
    "request_headers",
    "request_http_bytes",
    "request_errors_hide_secrets",
    // response
    "response_http_error_json_body",
    "response_http_error_other_bodies",
    "response_retry_after",
    "response_reports_completion",
    "response_interim_head_skipped",
    "response_every_split_same_message",
    "response_every_prefix_is_an_error",
    "response_random_damage_never_panics",
    "response_garbage_never_panics",
    // validation
    "validation_valid_arguments_unchanged",
    "validation_number_coercions",
    "validation_string_coercions",
    "validation_optional_null_dropped",
    "validation_single_value_wrapped",
    "validation_edit_arguments_repaired",
    "validation_error_texts",
    "validation_nested_error_paths",
    // agent
    "agent_length_stop_not_executed",
    "agent_error_stop_runs_no_tools",
    "agent_refusal_runs_no_tools",
    "agent_unknown_tool_and_bad_arguments",
    "agent_edit_repair_reaches_next_request",
    "agent_observer_hooks",
    "retry_schedule_then_give_up",
    "retry_success_resets_and_drops_failure",
    "retry_after_preferred_and_capped",
    "retry_not_for_non_retryable",
    "retry_disabled",
    "retry_classification",
    "retry_patterns_compile",
    "retry_delays",
    "print_mode_outputs",
    "regex_semantics",
    // js
    "js_number_formatting",
    "js_number_parsing",
    "js_json_parse_errors",
];

/// Runs one check by name. Returns `None` if there is no check with that name.
pub fn run(name: &str) -> Option<Result<(), String>> {
    if name == "checks_names_complete" {
        return Some(check_names_complete());
    }
    if let Some(result) = replay::run(name) {
        return Some(result);
    }
    if let Some(result) = stream::run(name) {
        return Some(result);
    }
    if let Some(result) = request::run(name) {
        return Some(result);
    }
    if let Some(result) = response::run(name) {
        return Some(result);
    }
    if let Some(result) = validation::run(name) {
        return Some(result);
    }
    if let Some(result) = agent::run(name) {
        return Some(result);
    }
    js::run(name)
}

/// Every submodule check is listed in `NAMES` exactly once, so none is silently skipped.
fn check_names_complete() -> Result<(), String> {
    let groups: &[&[&str]] = &[
        replay::NAMES,
        stream::NAMES,
        request::NAMES,
        response::NAMES,
        validation::NAMES,
        agent::NAMES,
        js::NAMES,
    ];
    let mut total = 1usize;
    for group in groups {
        for name in group.iter() {
            total += 1;
            let count = NAMES
                .iter()
                .filter(|listed: &&&str| **listed == *name)
                .count();
            if count != 1 {
                return Err(format!(
                    "{name}: expected once in checks::NAMES, found {count} times"
                ));
            }
        }
    }
    support::expect_eq("number of names in checks::NAMES", &total, &NAMES.len())
}
