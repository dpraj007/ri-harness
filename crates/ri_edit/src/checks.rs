//! Checks for this crate, written as plain functions so that both `cargo test` and the Rattle-built
//! `ri_selftest` binary can run them. Rattle has no test command, so `#[test]` alone is not enough.
//!
//! To add a check: write `fn check_x() -> Result<(), String>` in one of the modules below, add its
//! name to that module's `NAMES` and `run`, and to `NAMES` here (`names_match_modules` keeps the two
//! lists in step).

mod edge;
mod errors;
mod normalize;
mod pi_crlf;
mod pi_edit;
mod pi_fuzzy;
mod prepare;
mod robustness;
mod support;

/// The name of every check, in the order they should run.
pub const NAMES: &[&str] = &[
    // pi_edit
    "pi_replaces_text_in_file",
    "pi_fails_if_text_not_found",
    "pi_fails_if_text_appears_multiple_times",
    "pi_replaces_multiple_disjoint_regions",
    "pi_multi_edit_with_large_gaps_writes_all_edits",
    "pi_matches_against_original_not_incrementally",
    "pi_fails_when_edits_is_empty",
    "pi_fails_when_multi_edit_regions_overlap",
    "pi_does_not_partially_apply_edits",
    "pi_legacy_prepared_args_execute",
    // pi_fuzzy
    "pi_fuzzy_trailing_whitespace_stripped",
    "pi_fuzzy_fullwidth_chinese_punctuation",
    "pi_fuzzy_compatibility_equivalent_forms",
    "pi_fuzzy_smart_single_quotes",
    "pi_fuzzy_smart_double_quotes",
    "pi_fuzzy_unicode_dashes",
    "pi_fuzzy_non_breaking_space",
    "pi_fuzzy_prefers_exact_match",
    "pi_fuzzy_still_fails_when_not_found",
    "pi_fuzzy_detects_duplicates_after_normalization",
    "pi_fuzzy_multi_edit",
    "pi_fuzzy_preserves_correct_occurrence",
    "pi_fuzzy_preserves_untouched_lines_multi_edit",
    // pi_crlf
    "pi_crlf_matches_lf_old_text",
    "pi_crlf_preserved_after_edit",
    "pi_lf_preserved_for_lf_files",
    "pi_crlf_detects_duplicates_across_variants",
    "pi_bom_preserved_after_edit",
    "pi_crlf_and_bom_preserved_multi_edit",
    "pi_crlf_written_for_inserted_lines",
    "pi_lf_written_for_inserted_lines",
    "pi_crlf_kept_when_first_line_is_lf",
    "pi_lf_kept_when_first_line_is_crlf",
    "pi_lone_cr_kept_in_untouched_line",
    "pi_inserted_lines_take_replaced_line_ending_multi_edit",
    "pi_untouched_endings_kept_when_fuzzy_widens",
    "pi_lone_cr_not_merged_with_following_lf",
    "pi_inserted_cr_not_merged_with_kept_lf",
    "pi_random_mixed_endings_normalize_to_diffed_content",
    // prepare
    "pi_prepare_folds_top_level_old_and_new_text",
    "pi_prepare_appends_legacy_to_existing_edits",
    "pi_prepare_passes_valid_input_through",
    "pi_prepare_wraps_single_edit",
    "pi_prepare_leaves_unparseable_edits_alone",
    "prepare_needs_both_legacy_fields",
    "prepare_validation_errors",
    // errors
    "error_not_found_single_and_multi",
    "error_duplicate_single_and_multi",
    "error_empty_old_text_single_and_multi",
    "error_empty_old_text_checked_before_matching",
    "error_no_change_single_and_multi",
    "error_overlap_reports_file_order",
    "error_overlap_same_old_text_twice",
    "error_first_failing_edit_wins",
    "error_path_printed_verbatim",
    // edge
    "edge_empty_fuzzy_old_text_counts_utf16_units",
    "edge_empty_fuzzy_old_text_inserts_at_start",
    "edge_empty_file",
    "edge_line_count_changed_by_normalization",
    "edge_lone_cr_file_gets_cr_line_endings",
    "edge_bom_handling",
    "edge_fuzzy_match_rewrites_touched_lines",
    "edge_crlf_in_old_text",
    "edge_new_text_line_breaks_take_crlf",
    "edge_fuzzy_multibyte_lines",
    "edge_exact_edit_rematched_in_fuzzy_base",
    "edge_trim_end_uses_javascript_whitespace",
    "edge_nfkc_subset_in_edits",
    // normalize
    "unit_split_bom",
    "unit_normalize_to_lf",
    "unit_line_ending_at",
    "unit_fuzzy_code_point_sets",
    "unit_fuzzy_strips_trailing_whitespace_per_line",
    "unit_fuzzy_is_idempotent",
    "unit_fuzzy_find_and_count",
    "unit_nfkc_tables_sorted",
    "unit_nfkc_required_subset",
    "unit_nfkc_composition",
    "unit_nfkc_leaves_other_text_alone",
    // robustness
    "robust_large_file_exact_and_fuzzy",
    "robust_many_edits",
    "robust_random_inputs_never_panic",
    // this module
    "names_match_modules",
];

/// Runs one check by name. Returns `None` if there is no check with that name.
pub fn run(name: &str) -> Option<Result<(), String>> {
    if name == "names_match_modules" {
        return Some(names_match_modules());
    }
    if let Some(result) = pi_edit::run(name) {
        return Some(result);
    }
    if let Some(result) = pi_fuzzy::run(name) {
        return Some(result);
    }
    if let Some(result) = pi_crlf::run(name) {
        return Some(result);
    }
    if let Some(result) = prepare::run(name) {
        return Some(result);
    }
    if let Some(result) = errors::run(name) {
        return Some(result);
    }
    if let Some(result) = edge::run(name) {
        return Some(result);
    }
    if let Some(result) = normalize::run(name) {
        return Some(result);
    }
    robustness::run(name)
}

/// `NAMES` lists every module's checks, in module order, and nothing else.
fn names_match_modules() -> Result<(), String> {
    let modules: [&[&str]; 8] = [
        pi_edit::NAMES,
        pi_fuzzy::NAMES,
        pi_crlf::NAMES,
        prepare::NAMES,
        errors::NAMES,
        edge::NAMES,
        normalize::NAMES,
        robustness::NAMES,
    ];
    let mut expected: Vec<&str> = Vec::new();
    for names in modules {
        for name in names {
            expected.push(name);
        }
    }
    expected.push("names_match_modules");
    if expected.as_slice() == NAMES {
        return Ok(());
    }
    Err(format!(
        "NAMES has {} entries, the modules list {}; compare them in order",
        NAMES.len(),
        expected.len()
    ))
}
