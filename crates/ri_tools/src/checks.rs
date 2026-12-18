//! Checks for this crate, written as plain functions so that both `cargo test` and the Rattle-built
//! `ri_selftest` binary can run them. Rattle has no test command, so `#[test]` alone is not enough.
//!
//! To add a check: write `fn check_x() -> Result<(), String>` in one of the modules below, add its
//! name to `NAMES`, and add an arm to `run`.
//!
//! Ri's tools target Linux: their paths and error texts are Linux's, and `bash` needs `ri_os`, which
//! only runs processes on Linux. Elsewhere `NAMES` lists the checks that need neither, plus
//! `skipped_linux_only_checks`, which passes to record that the rest were skipped.

mod pure_paths;
mod pure_text;
mod samples;
// Most helpers serve the Linux-only checks.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod support;

#[cfg(target_os = "linux")]
mod bash_checks;
#[cfg(target_os = "linux")]
mod edit_checks;
#[cfg(target_os = "linux")]
mod read_checks;
#[cfg(target_os = "linux")]
mod replay;
#[cfg(target_os = "linux")]
mod replay_data;
#[cfg(target_os = "linux")]
mod write_checks;

/// The name of every check, in the order they should run.
#[cfg(target_os = "linux")]
pub const NAMES: &[&str] = &[
    "path_resolution_table",
    "path_spellings",
    "nfd_matches_javascript",
    "js_number_text_matches_javascript",
    "node_error_texts",
    "lossy_utf8_matches_node",
    "image_detection",
    "argument_errors",
    "spawn_error_text",
    "bash_missing_working_directory",
    "replay_recordings",
    "read_text_offset_and_limit",
    "read_truncation_notices",
    "read_errors_follow_node",
    "read_images_and_encodings",
    "read_path_forms",
    "write_creates_and_overwrites",
    "write_uses_the_path_as_written",
    "write_errors_follow_node",
    "edit_replaces_and_fails_like_pi",
    "edit_argument_forms",
    "edit_crlf_and_bom_on_disk",
    "edit_errors_follow_node",
    "edit_spellings",
    "bash_output_and_exit_codes",
    "bash_environment_is_exact",
    "bash_timeouts",
    "bash_full_output_file",
    "bash_interrupt_aborts",
];

/// The name of every check, in the order they should run.
#[cfg(not(target_os = "linux"))]
pub const NAMES: &[&str] = &[
    "path_resolution_table",
    "path_spellings",
    "nfd_matches_javascript",
    "js_number_text_matches_javascript",
    "node_error_texts",
    "lossy_utf8_matches_node",
    "image_detection",
    "argument_errors",
    "spawn_error_text",
    "bash_missing_working_directory",
    "skipped_linux_only_checks",
];

/// Runs one check by name. Returns `None` if there is no check with that name.
pub fn run(name: &str) -> Option<Result<(), String>> {
    match name {
        "path_resolution_table" => Some(pure_paths::path_resolution_table()),
        "path_spellings" => Some(pure_paths::path_spellings()),
        "nfd_matches_javascript" => Some(pure_paths::nfd_matches_javascript()),
        "js_number_text_matches_javascript" => Some(pure_text::js_number_text_matches_javascript()),
        "node_error_texts" => Some(pure_text::node_error_texts()),
        "lossy_utf8_matches_node" => Some(pure_text::lossy_utf8_matches_node()),
        "image_detection" => Some(pure_text::image_detection()),
        "argument_errors" => Some(pure_text::argument_errors()),
        "spawn_error_text" => Some(pure_text::spawn_error_text()),
        "bash_missing_working_directory" => Some(pure_text::bash_missing_working_directory()),
        _ => run_platform(name),
    }
}

#[cfg(not(target_os = "linux"))]
fn run_platform(name: &str) -> Option<Result<(), String>> {
    match name {
        // The file-system, replay and bash checks need Linux; they were skipped on this host.
        "skipped_linux_only_checks" => Some(Ok(())),
        _ => None,
    }
}

#[cfg(target_os = "linux")]
fn run_platform(name: &str) -> Option<Result<(), String>> {
    match name {
        "replay_recordings" => Some(replay::replay_recordings()),
        "read_text_offset_and_limit" => Some(read_checks::read_text_offset_and_limit()),
        "read_truncation_notices" => Some(read_checks::read_truncation_notices()),
        "read_errors_follow_node" => Some(read_checks::read_errors_follow_node()),
        "read_images_and_encodings" => Some(read_checks::read_images_and_encodings()),
        "read_path_forms" => Some(read_checks::read_path_forms()),
        "write_creates_and_overwrites" => Some(write_checks::write_creates_and_overwrites()),
        "write_uses_the_path_as_written" => Some(write_checks::write_uses_the_path_as_written()),
        "write_errors_follow_node" => Some(write_checks::write_errors_follow_node()),
        "edit_replaces_and_fails_like_pi" => Some(edit_checks::edit_replaces_and_fails_like_pi()),
        "edit_argument_forms" => Some(edit_checks::edit_argument_forms()),
        "edit_crlf_and_bom_on_disk" => Some(edit_checks::edit_crlf_and_bom_on_disk()),
        "edit_errors_follow_node" => Some(edit_checks::edit_errors_follow_node()),
        "edit_spellings" => Some(edit_checks::edit_spellings()),
        "bash_output_and_exit_codes" => Some(bash_checks::bash_output_and_exit_codes()),
        "bash_environment_is_exact" => Some(bash_checks::bash_environment_is_exact()),
        "bash_timeouts" => Some(bash_checks::bash_timeouts()),
        "bash_full_output_file" => Some(bash_checks::bash_full_output_file()),
        "bash_interrupt_aborts" => Some(bash_checks::bash_interrupt_aborts()),
        _ => None,
    }
}
