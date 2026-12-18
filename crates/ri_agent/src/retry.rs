//! Which failed turns are retried, and when: Pi's `isRetryableAssistantError` and `retryDelayMs`
//! (`packages/ai/src/utils/retry.ts`) with the session policy of `agent-session.ts` (3 retries,
//! 2000 ms doubling, at most 60 s per delay).
//!
//! The patterns are Pi's, verbatim, plus two deliberate additions: HTTP 529 (Anthropic's
//! `overloaded_error` status) joins the retryable status codes, and `enforced_spend_limit_reached`
//! (a 429 that is a spend cap, not a rate limit) is not retryable. A `retry-after` hint from the
//! provider is preferred over the computed delay, capped at the same maximum.
//!
//! Not ported: Pi does not retry a context-overflow error (it compacts instead); Ri has no compaction
//! and does not detect overflow, so such an error is classified by these patterns alone.

use crate::regex::Regex;
use crate::types::{AssistantMessage, StopReason};

/// The retry settings (Pi's `settings.retry`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetrySettings {
    pub enabled: bool,
    pub max_retries: u32,
    pub base_delay_ms: u64,
    pub max_delay_ms: u64,
}

impl Default for RetrySettings {
    fn default() -> Self {
        RetrySettings {
            enabled: true,
            max_retries: 3,
            base_delay_ms: 2000,
            max_delay_ms: 60_000,
        }
    }
}

const NON_RETRYABLE_PATTERNS: &[&str] = &[
    "GoUsageLimitError",
    "FreeUsageLimitError",
    "Monthly usage limit reached",
    "available balance",
    "insufficient_quota",
    "out of budget",
    "quota exceeded",
    "billing",
    "subscription_sharing_usage_limit_exceeded",
    "subscription_sharing_workplace_individual_usage_limit_exceeded",
    r#""code"\s*:\s*"?1308(?![0-9])"#,
    r"reached (?:your monthly|today's) .*?(?:allowance|limit)",
    "Monthly Google AI Ultra allowance reached",
    "is not available on the Google AI Ultra plan",
    // Ri: Anthropic's spend cap arrives as a 429 but does not clear by waiting.
    "enforced_spend_limit_reached",
];

const RETRYABLE_PATTERNS: &[&str] = &[
    "overloaded",
    "server_busy",
    "servers are currently busy",
    "currently experiencing high demand",
    "model is at capacity",
    "admission ceiling",
    "rate.?limit",
    "too many requests",
    "^throttling error:",
    "rate increased too quickly",
    // Ri adds 529 (Anthropic's overloaded status) to Pi's list.
    "(?<![a-z0-9])(?:429|500|502|503|504|520|524|525|529)(?![a-z0-9])",
    "service.?(?:is.?)?(?:temporarily.?)?unavailable",
    "provider.?(?:is.?)?temporarily.?unavailable",
    "server.?error",
    "internal.?error",
    "provider.?returned.?(?:an.?)?error",
    r#""type"\s*:\s*"api_error""#,
    "exceeded request buffer limit while retrying upstream",
    "unable to forward upstream",
    "upstream.?request.?failed",
    "upstream_stream_read_error",
    "stream was interrupted",
    "http/?2 stream failed",
    "upstream.?sse.?stream.?failed",
    "network.?error",
    "connection.?error",
    "connection.?refused",
    "connection.?lost",
    "connection.?closed",
    "other side closed",
    "fetch failed",
    r"request to \S+ failed, reason:",
    "getaddrinfo",
    "(?<![a-z0-9_])(?:ECONNRESET|ECONNABORTED|ECONNREFUSED|ETIMEDOUT|EPIPE)(?![a-z0-9_])",
    "connection reset by peer",
    "ENOTFOUND",
    "EAI_AGAIN",
    "upstream.?connect",
    "reset before headers",
    "socket hang up",
    "socket connection was closed",
    "timed? out",
    "timeout",
    "terminated",
    "websocket.?closed",
    "websocket.?error",
    "websocket.?connection.?limit.?reached",
    "ended without",
    "stream ended before message_stop",
    "stream ended before a terminal response event",
    "http2 request did not get a response",
    "provider finish_reason: error",
    "provider stopped with: error",
    "provider stopped with: malformed_response",
    "returned an empty response",
    "stopped before completing the response",
    "stream disconnected before completion",
    "cut short after the reply had begun",
    "ended the response before it was complete",
    "connection to the provider was reset",
    "reported a failure while generating the response",
    "pending stream has been canceled",
    "retry delay",
    "you can retry your request",
    "try your request again",
    "please retry your request",
    "repeat the request later",
    "ResourceExhausted",
    "subscription_sharing_usage_unavailable",
    "subscription_sharing_user_unavailable",
];

/// Every classifier pattern, for the check that all of them compile.
pub fn all_patterns() -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    out.extend_from_slice(NON_RETRYABLE_PATTERNS);
    out.extend_from_slice(RETRYABLE_PATTERNS);
    out
}

fn any_match(patterns: &[&str], text: &str) -> bool {
    patterns
        .iter()
        .any(|pattern: &&str| match Regex::new(pattern) {
            Ok(regex) => regex.is_match(text),
            Err(_) => false,
        })
}

/// Pi's `isRetryableAssistantError` for an error text.
pub fn is_retryable_error_text(text: &str) -> bool {
    if text.is_empty() || any_match(NON_RETRYABLE_PATTERNS, text) {
        return false;
    }
    any_match(RETRYABLE_PATTERNS, text)
}

/// Whether a finished turn should be retried: an `Error` stop with a retryable message.
pub fn is_retryable(message: &AssistantMessage) -> bool {
    message.stop_reason == StopReason::Error
        && message
            .error_message
            .as_deref()
            .map(is_retryable_error_text)
            .unwrap_or(false)
}

/// Pi's `retryDelayMs`: `base * 2^(attempt-1)`, capped. `attempt` counts from 1.
pub fn retry_delay_ms(settings: &RetrySettings, attempt: u32) -> u64 {
    let exponent = attempt.saturating_sub(1).min(62);
    let factor: u64 = 1u64 << exponent;
    settings
        .base_delay_ms
        .saturating_mul(factor)
        .min(settings.max_delay_ms)
}

/// The delay before retry `attempt`: the provider's `retry-after` when it sent one, capped like the
/// computed delay, otherwise the computed delay.
pub fn delay_for(settings: &RetrySettings, attempt: u32, retry_after_ms: Option<u64>) -> u64 {
    match retry_after_ms {
        Some(hint) => hint.min(settings.max_delay_ms),
        None => retry_delay_ms(settings, attempt),
    }
}
