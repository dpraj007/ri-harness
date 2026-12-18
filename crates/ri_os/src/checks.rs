//! Checks for this crate, written as plain functions so that both `cargo test` and the Rattle-built
//! `ri_selftest` binary can run them. Rattle has no test command, so `#[test]` alone is not enough.
//!
//! To add a check: write `fn check_x() -> Result<(), String>`, add its name to `NAMES`, and add an arm
//! to `run`.
//!
//! The process checks need Linux. Elsewhere `NAMES` lists only the portable checks plus
//! `skipped_linux_only_process_checks`, which passes to record that they were skipped.

mod portable;

#[cfg(target_os = "linux")]
mod basic;
#[cfg(target_os = "linux")]
mod resources;
#[cfg(target_os = "linux")]
mod streams;
#[cfg(target_os = "linux")]
mod support;
#[cfg(target_os = "linux")]
mod timeouts;

/// The name of every check, in the order they should run.
#[cfg(target_os = "linux")]
pub const NAMES: &[&str] = &[
    "exit_code_and_output",
    "stderr_merged_in_order",
    "stderr_separate_when_not_merged",
    "signal_reports_128_plus",
    "program_not_found",
    "env_passed_exactly",
    "sigpipe_default_in_child",
    "shell_is_bash",
    "large_output_streamed",
    "stdin_round_trip_through_cat",
    "stdin_while_both_outputs_fill",
    "stdin_null_is_eof",
    "unread_stdin_is_dropped",
    "sink_false_stops_child",
    "keep_running_false_aborts",
    "timeout_kills_promptly",
    "timeout_kills_grandchildren",
    "background_holds_pipe_until_timeout",
    "background_waited_for_without_timeout",
    "exit_is_noticed_promptly",
    "no_descriptor_leak",
    "pipe_ends_not_inherited",
    "private_temp_file",
    "nul_bytes_rejected",
    "now_unix_millis_is_recent",
    "temp_dir_exists",
];

/// The name of every check, in the order they should run.
#[cfg(not(target_os = "linux"))]
pub const NAMES: &[&str] = &[
    "nul_bytes_rejected",
    "now_unix_millis_is_recent",
    "temp_dir_exists",
    "run_reports_unsupported",
    "skipped_linux_only_process_checks",
];

/// Runs one check by name. Returns `None` if there is no check with that name.
pub fn run(name: &str) -> Option<Result<(), String>> {
    match name {
        "nul_bytes_rejected" => Some(portable::nul_bytes_rejected()),
        "now_unix_millis_is_recent" => Some(portable::now_unix_millis_is_recent()),
        "temp_dir_exists" => Some(portable::temp_dir_exists()),
        _ => run_platform(name),
    }
}

#[cfg(not(target_os = "linux"))]
fn run_platform(name: &str) -> Option<Result<(), String>> {
    match name {
        "run_reports_unsupported" => Some(portable::run_reports_unsupported()),
        "skipped_linux_only_process_checks" => Some(portable::linux_only_checks_skipped()),
        _ => None,
    }
}

#[cfg(target_os = "linux")]
fn run_platform(name: &str) -> Option<Result<(), String>> {
    match name {
        "exit_code_and_output" => Some(basic::exit_code_and_output()),
        "stderr_merged_in_order" => Some(basic::stderr_merged_in_order()),
        "stderr_separate_when_not_merged" => Some(basic::stderr_separate_when_not_merged()),
        "signal_reports_128_plus" => Some(basic::signal_reports_128_plus()),
        "program_not_found" => Some(basic::program_not_found()),
        "env_passed_exactly" => Some(basic::env_passed_exactly()),
        "sigpipe_default_in_child" => Some(basic::sigpipe_default_in_child()),
        "shell_is_bash" => Some(basic::shell_is_bash()),
        "large_output_streamed" => Some(streams::large_output_streamed()),
        "stdin_round_trip_through_cat" => Some(streams::stdin_round_trip_through_cat()),
        "stdin_while_both_outputs_fill" => Some(streams::stdin_while_both_outputs_fill()),
        "stdin_null_is_eof" => Some(streams::stdin_null_is_eof()),
        "unread_stdin_is_dropped" => Some(streams::unread_stdin_is_dropped()),
        "sink_false_stops_child" => Some(streams::sink_false_stops_child()),
        "keep_running_false_aborts" => Some(streams::keep_running_false_aborts()),
        "timeout_kills_promptly" => Some(timeouts::timeout_kills_promptly()),
        "timeout_kills_grandchildren" => Some(timeouts::timeout_kills_grandchildren()),
        "background_holds_pipe_until_timeout" => Some(timeouts::background_holds_pipe_until_timeout()),
        "background_waited_for_without_timeout" => Some(timeouts::background_waited_for_without_timeout()),
        "exit_is_noticed_promptly" => Some(timeouts::exit_is_noticed_promptly()),
        "no_descriptor_leak" => Some(resources::no_descriptor_leak()),
        "pipe_ends_not_inherited" => Some(resources::pipe_ends_not_inherited()),
        "private_temp_file" => Some(resources::private_temp_file()),
        _ => None,
    }
}
