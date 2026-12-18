//! Checks for this crate, written as plain functions so that both `cargo test` and the Rattle-built
//! `ri_selftest` binary can run them. Rattle has no test command, so `#[test]` alone is not enough.
//!
//! To add a check: write `fn check_x() -> Result<(), String>` in the submodule for its area, add its
//! name to that submodule's `NAMES` and `run`, and add the name to `NAMES` here. The check
//! `checks_names_complete` fails if a submodule name is missing here.

mod body;
mod chunked;
mod fixtures;
mod head;
mod pipeline;
mod request;
mod robust;
mod sse;
mod sse_stream;
mod support;
mod url;

/// The name of every check, in the order they should run.
pub const NAMES: &[&str] = &[
    "checks_names_complete",
    "error_messages",
    // sse
    "sse_pi_every_chunking_and_line_ending",
    "sse_pi_crlf_split_across_pushes",
    "sse_pi_empty_event_name_not_carried",
    "sse_pi_comment_only_event_dropped",
    "sse_comment_lines_ignored",
    "sse_event_field_sets_name",
    "sse_data_lines_joined",
    "sse_one_space_removed_after_colon",
    "sse_unknown_fields_ignored",
    "sse_blank_line_dispatches",
    "sse_lone_cr_and_mixed_line_ends",
    "sse_utf8_split_across_pushes",
    "sse_invalid_utf8_replaced",
    "sse_leading_bom_skipped",
    "sse_final_event_without_blank_line",
    "sse_event_without_data_dispatched",
    "sse_limit_enforced",
    "sse_large_event_in_many_pushes",
    // sse_stream
    "sse_stream_pi_minimal_every_split",
    "sse_stream_pi_unknown_events_after_stop",
    "sse_stream_full_whole",
    "sse_stream_full_byte_by_byte",
    "sse_stream_full_every_split",
    "sse_stream_full_crlf_every_split",
    "sse_stream_full_every_chunk_size",
    // head
    "head_parses_status_and_headers",
    "head_every_split_and_byte_by_byte",
    "head_bare_lf_line_ends",
    "head_empty_reason",
    "head_obsolete_folding",
    "head_malformed_status_lines",
    "head_malformed_header_lines",
    "head_size_and_count_limits",
    "head_push_after_finish_is_misuse",
    "head_interim_response_then_final",
    // chunked
    "chunked_whole",
    "chunked_byte_by_byte",
    "chunked_every_split",
    "chunked_generated_body_every_split",
    "chunked_stops_at_end_of_body",
    "chunked_bare_lf_tolerated",
    "chunked_malformed_inputs",
    "chunked_size_overflow",
    "chunked_line_and_trailer_limits",
    "chunked_error_is_sticky",
    // body
    "framing_no_body_cases",
    "framing_transfer_encoding_and_length",
    "framing_rejects_bad_headers",
    "body_content_length_every_split",
    "body_content_length_incomplete",
    "body_until_close",
    "body_empty_and_zero_length",
    "body_chunked_incomplete",
    // pipeline
    "pipeline_chunked_sse_whole",
    "pipeline_chunked_sse_byte_by_byte",
    "pipeline_chunked_sse_every_split",
    "pipeline_content_length_sse",
    "pipeline_until_close_sse",
    // request
    "request_exact_bytes_post",
    "request_exact_bytes_get",
    "request_caller_framing_headers",
    "request_header_injection_rejected",
    "request_bad_method_and_target_rejected",
    "request_host_required",
    "request_errors_hide_header_values",
    // url
    "url_accepts_valid_urls",
    "url_rejects_invalid_urls",
    "url_reject_reasons",
    "url_authority_and_host_header",
    "url_join_path",
    // robust
    "robust_random_inputs",
    "robust_mutated_response",
];

/// Runs one check by name. Returns `None` if there is no check with that name.
pub fn run(name: &str) -> Option<Result<(), String>> {
    match name {
        "checks_names_complete" => return Some(check_names_complete()),
        "error_messages" => return Some(check_error_messages()),
        _ => {}
    }
    if let Some(result) = sse::run(name) {
        return Some(result);
    }
    if let Some(result) = sse_stream::run(name) {
        return Some(result);
    }
    if let Some(result) = head::run(name) {
        return Some(result);
    }
    if let Some(result) = chunked::run(name) {
        return Some(result);
    }
    if let Some(result) = body::run(name) {
        return Some(result);
    }
    if let Some(result) = pipeline::run(name) {
        return Some(result);
    }
    if let Some(result) = request::run(name) {
        return Some(result);
    }
    if let Some(result) = url::run(name) {
        return Some(result);
    }
    robust::run(name)
}

/// Every submodule check is listed in `NAMES` exactly once, so none is silently skipped.
fn check_names_complete() -> Result<(), String> {
    let groups: &[&[&str]] = &[
        sse::NAMES,
        sse_stream::NAMES,
        head::NAMES,
        chunked::NAMES,
        body::NAMES,
        pipeline::NAMES,
        request::NAMES,
        url::NAMES,
        robust::NAMES,
    ];
    let mut total = 2usize;
    for group in groups {
        for name in group.iter() {
            total += 1;
            let mut count = 0usize;
            for listed in NAMES {
                if listed == name {
                    count += 1;
                }
            }
            if count != 1 {
                return Err(format!(
                    "{name}: expected once in checks::NAMES, found {count} times"
                ));
            }
        }
    }
    support::expect_eq("number of names in checks::NAMES", &total, &NAMES.len())
}

fn check_error_messages() -> Result<(), String> {
    use crate::error::Error;
    let cases: Vec<(Error, &str)> = vec![
        (
            Error::SseEventTooLarge { limit: 10 },
            "server-sent event is larger than the limit of 10 bytes",
        ),
        (
            Error::HeadTooLarge { limit: 65536 },
            "HTTP response head is larger than the limit of 65536 bytes",
        ),
        (
            Error::BadStatusLine {
                line: crate::ascii::quote(b"HTTP/9 \x01"),
                reason: "unsupported HTTP version",
            },
            "malformed HTTP status line \"HTTP/9 \\x01\": unsupported HTTP version",
        ),
        (
            Error::ChunkSizeOverflow,
            "malformed chunked body: chunk size does not fit in 64 bits",
        ),
        (
            Error::InvalidUrl {
                reason: "URL has no host",
            },
            "invalid URL: URL has no host",
        ),
        (
            Error::IncompleteBody {
                detail: String::from("3 bytes of the content-length body are missing"),
            },
            "connection closed before the response body was complete: 3 bytes of the content-length body are missing",
        ),
    ];
    for case in &cases {
        support::expect_eq("message", &String::from(case.1), &case.0.to_string())?;
    }
    let long = crate::ascii::quote("x".repeat(100).as_bytes());
    support::expect_eq(
        "quote truncates",
        &format!("\"{}...\"", "x".repeat(64)),
        &long,
    )
}
