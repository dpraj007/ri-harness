//! Checks for this crate, written as plain functions so that both `cargo test` and the Rattle-built
//! `ri_selftest` binary can run them. Rattle has no test command, so `#[test]` alone is not enough.
//!
//! To add a check: write `fn check_x() -> Result<(), String>`, add its name to `NAMES`, and add an arm
//! to `run`.
//!
//! Most expected strings are copied from Pi's tests (MIT, Copyright (c) 2026 Earendil Inc.); the tables
//! in `read_rows` and `bash_rows` were generated from Pi's TypeScript re-implemented in Node.

mod bash;
mod bash_rows;
mod expect;
mod head;
mod read;
mod read_rows;
mod size;
mod slicing;
mod stream;
mod tail;
mod util;

/// The name of every check, in the order they should run.
pub const NAMES: &[&str] = &[
    "format_size_bytes",
    "format_size_kilobytes",
    "format_size_rounds_ties_up",
    "format_size_megabytes",
    "constants_match_pi",
    "head_keeps_fitting_text",
    "head_truncates_by_lines",
    "head_truncates_by_bytes",
    "head_first_line_exceeds_limit",
    "head_reports_lines_when_only_final_newline_overflows",
    "head_zero_limits",
    "tail_truncates_by_lines",
    "tail_truncates_by_bytes",
    "tail_partial_line_cuts_on_char_boundary",
    "tail_partial_line_before_blank_lines",
    "tail_no_partial_after_text_line",
    "tail_blank_follows_javascript_trim",
    "tail_line_limit_wins_after_partial",
    "tail_zero_limits",
    "truncate_line_does_not_split_emoji",
    "truncate_line_keeps_emoji_at_limit",
    "truncate_line_counts_utf16_units",
    "slices_never_split_a_pair",
    "slices_match_plain_slicing",
    "read_fits_within_limits",
    "read_truncates_by_lines",
    "read_truncates_by_bytes",
    "read_offset_and_limit",
    "read_offset_beyond_end",
    "read_first_line_too_large",
    "read_counts_trailing_newline_as_line",
    "read_unusual_ranges",
    "read_extreme_arguments_do_not_panic",
    "read_matrix_matches_pi_reference",
    "bash_matches_pi_reference",
    "bash_exit_code_text",
    "bash_errors_keep_only_their_message",
    "bash_timeout_argument",
    "output_tail_counts_and_finish",
    "stream_decoder_matches_whole_decoding",
    "stream_decoder_byte_order_mark",
    "stream_decoder_holds_incomplete_sequences",
    "large_inputs_stay_linear",
];

/// Runs one check by name. Returns `None` if there is no check with that name.
pub fn run(name: &str) -> Option<Result<(), String>> {
    let result = match name {
        "format_size_bytes" => size::check_format_size_bytes(),
        "format_size_kilobytes" => size::check_format_size_kilobytes(),
        "format_size_rounds_ties_up" => size::check_format_size_rounds_ties_up(),
        "format_size_megabytes" => size::check_format_size_megabytes(),
        "constants_match_pi" => head::check_constants_match_pi(),
        "head_keeps_fitting_text" => head::check_head_keeps_fitting_text(),
        "head_truncates_by_lines" => head::check_head_truncates_by_lines(),
        "head_truncates_by_bytes" => head::check_head_truncates_by_bytes(),
        "head_first_line_exceeds_limit" => head::check_head_first_line_exceeds_limit(),
        "head_reports_lines_when_only_final_newline_overflows" => {
            head::check_head_reports_lines_when_only_final_newline_overflows()
        }
        "head_zero_limits" => head::check_head_zero_limits(),
        "tail_truncates_by_lines" => tail::check_tail_truncates_by_lines(),
        "tail_truncates_by_bytes" => tail::check_tail_truncates_by_bytes(),
        "tail_partial_line_cuts_on_char_boundary" => {
            tail::check_tail_partial_line_cuts_on_char_boundary()
        }
        "tail_partial_line_before_blank_lines" => {
            tail::check_tail_partial_line_before_blank_lines()
        }
        "tail_no_partial_after_text_line" => tail::check_tail_no_partial_after_text_line(),
        "tail_blank_follows_javascript_trim" => tail::check_tail_blank_follows_javascript_trim(),
        "tail_line_limit_wins_after_partial" => tail::check_tail_line_limit_wins_after_partial(),
        "tail_zero_limits" => tail::check_tail_zero_limits(),
        "truncate_line_does_not_split_emoji" => slicing::check_truncate_line_does_not_split_emoji(),
        "truncate_line_keeps_emoji_at_limit" => slicing::check_truncate_line_keeps_emoji_at_limit(),
        "truncate_line_counts_utf16_units" => slicing::check_truncate_line_counts_utf16_units(),
        "slices_never_split_a_pair" => slicing::check_slices_never_split_a_pair(),
        "slices_match_plain_slicing" => slicing::check_slices_match_plain_slicing(),
        "read_fits_within_limits" => read::check_read_fits_within_limits(),
        "read_truncates_by_lines" => read::check_read_truncates_by_lines(),
        "read_truncates_by_bytes" => read::check_read_truncates_by_bytes(),
        "read_offset_and_limit" => read::check_read_offset_and_limit(),
        "read_offset_beyond_end" => read::check_read_offset_beyond_end(),
        "read_first_line_too_large" => read::check_read_first_line_too_large(),
        "read_counts_trailing_newline_as_line" => {
            read::check_read_counts_trailing_newline_as_line()
        }
        "read_unusual_ranges" => read::check_read_unusual_ranges(),
        "read_extreme_arguments_do_not_panic" => read::check_read_extreme_arguments_do_not_panic(),
        "read_matrix_matches_pi_reference" => read::check_read_matrix_matches_pi_reference(),
        "bash_matches_pi_reference" => bash::check_bash_matches_pi_reference(),
        "bash_exit_code_text" => bash::check_bash_exit_code_text(),
        "bash_errors_keep_only_their_message" => bash::check_bash_errors_keep_only_their_message(),
        "bash_timeout_argument" => bash::check_bash_timeout_argument(),
        "output_tail_counts_and_finish" => bash::check_output_tail_counts_and_finish(),
        "stream_decoder_matches_whole_decoding" => {
            stream::check_stream_decoder_matches_whole_decoding()
        }
        "stream_decoder_byte_order_mark" => stream::check_stream_decoder_byte_order_mark(),
        "stream_decoder_holds_incomplete_sequences" => {
            stream::check_stream_decoder_holds_incomplete_sequences()
        }
        "large_inputs_stay_linear" => stream::check_large_inputs_stay_linear(),
        _ => return None,
    };
    Some(result)
}
