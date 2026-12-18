//! Checks for this crate, written as plain functions so that both `cargo test` and the Rattle-built
//! `ri_selftest` binary can run them. Rattle has no test command, so `#[test]` alone is not enough.

mod args;
mod context;
mod support;
mod transport;

/// The name of every check, in the order they should run.
pub const NAMES: &[&str] = &[
    "args_defaults",
    "args_values_and_inline_values",
    "args_positionals_and_files",
    "args_thinking_levels",
    "args_tool",
    "args_errors",
    "args_help_mentions_every_option",
    "context_files_order_and_candidates",
    "context_files_global_first_and_deduplicated",
    "context_files_strip_bom_and_skip_directories",
    "curl_config_exact",
    "curl_config_rejects_injection",
    "curl_arguments_hold_no_secrets",
    "tcp_round_trip",
    "tcp_stops_when_sink_is_done",
    "tcp_connect_failure_is_an_error",
];

/// Runs one check by name. Returns `None` if there is no check with that name.
pub fn run(name: &str) -> Option<Result<(), String>> {
    match name {
        "args_defaults" => Some(args::check_defaults()),
        "args_values_and_inline_values" => Some(args::check_values_and_inline_values()),
        "args_positionals_and_files" => Some(args::check_positionals_and_files()),
        "args_thinking_levels" => Some(args::check_thinking_levels()),
        "args_tool" => Some(args::check_tool()),
        "args_errors" => Some(args::check_errors()),
        "args_help_mentions_every_option" => Some(args::check_help_mentions_every_option()),
        "context_files_order_and_candidates" => Some(context::check_order_and_candidates()),
        "context_files_global_first_and_deduplicated" => Some(context::check_global_first_and_deduplicated()),
        "context_files_strip_bom_and_skip_directories" => Some(context::check_strip_bom_and_skip_directories()),
        "curl_config_exact" => Some(transport::check_curl_config_exact()),
        "curl_config_rejects_injection" => Some(transport::check_curl_config_rejects_injection()),
        "curl_arguments_hold_no_secrets" => Some(transport::check_curl_arguments_hold_no_secrets()),
        "tcp_round_trip" => Some(transport::check_tcp_round_trip()),
        "tcp_stops_when_sink_is_done" => Some(transport::check_tcp_stops_when_sink_is_done()),
        "tcp_connect_failure_is_an_error" => Some(transport::check_tcp_connect_failure_is_an_error()),
        _ => None,
    }
}
