//! Checks for this crate, written as plain functions so that both `cargo test` and the Rattle-built
//! `ri_selftest` binary can run them. Rattle has no test command, so `#[test]` alone is not enough.
//!
//! To add a check: write `fn check_x() -> Result<(), String>`, add its name to `NAMES`, and add an arm
//! to `run`.

mod numbers;
mod output;
mod strings;
mod structure;
mod suite;
mod suite_data;
mod support;

/// The name of every check, in the order they should run.
pub const NAMES: &[&str] = &[
    "suite_accepts_y_cases",
    "suite_rejects_n_cases",
    "suite_i_cases_as_documented",
    "suite_round_trips",
    "suite_selected_values",
    "decodes_each_escape",
    "writes_each_escape",
    "surrogate_pairs",
    "lone_surrogates_become_replacement",
    "rejects_bad_strings",
    "large_string_round_trip",
    "depth_limit",
    "deep_input_does_not_crash",
    "duplicate_keys",
    "rejects_malformed_documents",
    "accepts_whitespace_and_scalars",
    "error_offsets",
    "as_i64",
    "as_u64_and_f64",
    "number_text_is_kept",
    "rejects_bad_numbers",
    "number_constructors",
    "compact_output_matches_javascript",
    "pretty_output_matches_javascript",
    "scalar_and_empty_output",
    "writes_values_deeper_than_parse_limit",
    "builder_round_trip",
    "accessors",
];

/// Runs one check by name. Returns `None` if there is no check with that name.
pub fn run(name: &str) -> Option<Result<(), String>> {
    let result = match name {
        "suite_accepts_y_cases" => suite::check_suite_accepts_y_cases(),
        "suite_rejects_n_cases" => suite::check_suite_rejects_n_cases(),
        "suite_i_cases_as_documented" => suite::check_suite_i_cases_as_documented(),
        "suite_round_trips" => suite::check_suite_round_trips(),
        "suite_selected_values" => suite::check_suite_selected_values(),
        "decodes_each_escape" => strings::check_decodes_each_escape(),
        "writes_each_escape" => strings::check_writes_each_escape(),
        "surrogate_pairs" => strings::check_surrogate_pairs(),
        "lone_surrogates_become_replacement" => strings::check_lone_surrogates_become_replacement(),
        "rejects_bad_strings" => strings::check_rejects_bad_strings(),
        "large_string_round_trip" => strings::check_large_string_round_trip(),
        "depth_limit" => structure::check_depth_limit(),
        "deep_input_does_not_crash" => structure::check_deep_input_does_not_crash(),
        "duplicate_keys" => structure::check_duplicate_keys(),
        "rejects_malformed_documents" => structure::check_rejects_malformed_documents(),
        "accepts_whitespace_and_scalars" => structure::check_accepts_whitespace_and_scalars(),
        "error_offsets" => structure::check_error_offsets(),
        "as_i64" => numbers::check_as_i64(),
        "as_u64_and_f64" => numbers::check_as_u64_and_f64(),
        "number_text_is_kept" => numbers::check_number_text_is_kept(),
        "rejects_bad_numbers" => numbers::check_rejects_bad_numbers(),
        "number_constructors" => numbers::check_number_constructors(),
        "compact_output_matches_javascript" => output::check_compact_output_matches_javascript(),
        "pretty_output_matches_javascript" => output::check_pretty_output_matches_javascript(),
        "scalar_and_empty_output" => output::check_scalar_and_empty_output(),
        "writes_values_deeper_than_parse_limit" => {
            output::check_writes_values_deeper_than_parse_limit()
        }
        "builder_round_trip" => output::check_builder_round_trip(),
        "accessors" => output::check_accessors(),
        _ => return None,
    };
    Some(result)
}
