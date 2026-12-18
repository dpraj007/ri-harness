//! What a request is built from besides the transcript and the tools.

/// `max_tokens` when the caller sets none: the API reference's recommendation for streaming requests.
pub const DEFAULT_MAX_TOKENS: u64 = 64000;

/// `output_config.effort` for adaptive thinking.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effort {
    Low,
    Medium,
    High,
    XHigh,
    Max,
}

impl Effort {
    pub fn as_str(self) -> &'static str {
        match self {
            Effort::Low => "low",
            Effort::Medium => "medium",
            Effort::High => "high",
            Effort::XHigh => "xhigh",
            Effort::Max => "max",
        }
    }
}

/// The `thinking` request field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Thinking {
    /// `"thinking": {"type": "disabled"}`: what Pi sends for a reasoning model with thinking off (the
    /// recordings). Current Claude models reject it.
    Disabled,
    /// `"thinking": {"type": "adaptive"}`, then `"output_config": {"effort": ..}` when an effort is
    /// given: the placement of Pi's adaptive-model branch. Pi also sends `display: "summarized"`;
    /// Ri leaves the display to the API default.
    Adaptive { effort: Option<Effort> },
    /// No `thinking` field at all.
    Omitted,
}

/// Prompt-cache breakpoints (`cache_control`), as Pi's `cacheRetention`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CacheRetention {
    /// `{"type": "ephemeral"}`.
    Short,
    /// `{"type": "ephemeral", "ttl": "1h"}` (Pi's `PI_CACHE_RETENTION=long`).
    Long,
    /// No breakpoints.
    None,
}

/// Everything about a request that is not the transcript or the tools.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestConfig {
    pub model: String,
    pub max_tokens: u64,
    /// Sent as one text block; nothing is sent when empty.
    pub system_prompt: String,
    pub thinking: Thinking,
    pub cache: CacheRetention,
}

impl RequestConfig {
    /// Defaults for the real API: `max_tokens` 64000, adaptive thinking at the model's default
    /// effort, short-lived cache breakpoints.
    pub fn new(model: &str, system_prompt: &str) -> RequestConfig {
        RequestConfig {
            model: model.to_string(),
            max_tokens: DEFAULT_MAX_TOKENS,
            system_prompt: system_prompt.to_string(),
            thinking: Thinking::Adaptive { effort: None },
            cache: CacheRetention::Short,
        }
    }
}
