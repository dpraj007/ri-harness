//! The Messages API request body, byte for byte as Pi's `buildParams` / `convertMessages` /
//! `convertTools` (`packages/ai/src/api/anthropic-messages.ts`) build it and `JSON.stringify` writes it.
//!
//! Field order: `model`, `messages`, `max_tokens`, `stream`, `system`, `tools`, `thinking`,
//! `output_config`. `cache_control` goes in exactly three places: the system block, the last tool,
//! and the last block of the last message when that message is a user message.
//! The body is written straight into one string from borrowed messages, so building it is linear in
//! the size of the transcript and copies nothing.

use ri_json::{write_escaped, write_json};

use crate::anthropic::config::{CacheRetention, RequestConfig, Thinking};
use crate::anthropic::replay::{BlockRef, Param, ResultRef, replay_params};
use crate::tool_specs::ToolSpec;
use crate::types::{Block, Message};

/// The JSON body of one request.
pub fn build_request_body(
    config: &RequestConfig,
    tools: &[ToolSpec],
    messages: &[Message],
) -> String {
    let params = replay_params(messages);
    let cache = cache_control(config.cache);
    let mut out = String::with_capacity(8192 + config.system_prompt.len());
    out.push_str("{\"model\":");
    write_escaped(&mut out, config.model.as_str());
    out.push_str(",\"messages\":[");
    let last_user = match params.last() {
        Some(Param::User(_)) | Some(Param::ToolResults(_)) => params.len().checked_sub(1),
        _ => None,
    };
    for (index, param) in params.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        let marker = if last_user == Some(index) {
            cache
        } else {
            None
        };
        write_param(&mut out, param, marker);
    }
    out.push_str("],\"max_tokens\":");
    out.push_str(config.max_tokens.to_string().as_str());
    out.push_str(",\"stream\":true");
    if !config.system_prompt.is_empty() {
        out.push_str(",\"system\":[{\"type\":\"text\",\"text\":");
        write_escaped(&mut out, config.system_prompt.as_str());
        push_cache_control(&mut out, cache);
        out.push_str("}]");
    }
    if !tools.is_empty() {
        out.push_str(",\"tools\":[");
        for (index, tool) in tools.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            let marker = if index + 1 == tools.len() {
                cache
            } else {
                None
            };
            write_tool(&mut out, tool, marker);
        }
        out.push(']');
    }
    write_thinking(&mut out, config.thinking);
    out.push('}');
    out
}

fn cache_control(retention: CacheRetention) -> Option<&'static str> {
    match retention {
        CacheRetention::Short => Some("{\"type\":\"ephemeral\"}"),
        CacheRetention::Long => Some("{\"type\":\"ephemeral\",\"ttl\":\"1h\"}"),
        CacheRetention::None => None,
    }
}

fn push_cache_control(out: &mut String, marker: Option<&str>) {
    if let Some(value) = marker {
        out.push_str(",\"cache_control\":");
        out.push_str(value);
    }
}

fn write_thinking(out: &mut String, thinking: Thinking) {
    match thinking {
        Thinking::Disabled => out.push_str(",\"thinking\":{\"type\":\"disabled\"}"),
        Thinking::Adaptive { effort } => {
            out.push_str(",\"thinking\":{\"type\":\"adaptive\"}");
            if let Some(level) = effort {
                out.push_str(",\"output_config\":{\"effort\":\"");
                out.push_str(level.as_str());
                out.push_str("\"}");
            }
        }
        Thinking::Omitted => {}
    }
}

fn write_param(out: &mut String, param: &Param<'_>, marker: Option<&str>) {
    match param {
        Param::User(text) => {
            out.push_str("{\"role\":\"user\",\"content\":[{\"type\":\"text\",\"text\":");
            write_escaped(out, text);
            push_cache_control(out, marker);
            out.push_str("}]}");
        }
        Param::Assistant(blocks) => {
            out.push_str("{\"role\":\"assistant\",\"content\":[");
            for (index, block) in blocks.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write_block(out, block);
            }
            out.push_str("]}");
        }
        Param::ToolResults(results) => {
            out.push_str("{\"role\":\"user\",\"content\":[");
            for (index, result) in results.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                let last = if index + 1 == results.len() {
                    marker
                } else {
                    None
                };
                write_result(out, result, last);
            }
            out.push_str("]}");
        }
    }
}

fn write_block(out: &mut String, block: &BlockRef<'_>) {
    match block {
        BlockRef::Text(text) => {
            out.push_str("{\"type\":\"text\",\"text\":");
            write_escaped(out, text);
            out.push('}');
        }
        BlockRef::Thinking { text, signature } => {
            out.push_str("{\"type\":\"thinking\",\"thinking\":");
            write_escaped(out, text);
            out.push_str(",\"signature\":");
            write_escaped(out, signature);
            out.push('}');
        }
        BlockRef::Redacted(data) => {
            out.push_str("{\"type\":\"redacted_thinking\",\"data\":");
            write_escaped(out, data);
            out.push('}');
        }
        BlockRef::ToolUse(Block::ToolCall {
            id,
            name,
            arguments,
            ..
        }) => {
            out.push_str("{\"type\":\"tool_use\",\"id\":");
            write_escaped(out, id.as_str());
            out.push_str(",\"name\":");
            write_escaped(out, name.as_str());
            out.push_str(",\"input\":");
            write_json(out, arguments);
            out.push('}');
        }
        // `BlockRef::ToolUse` only ever holds a tool call.
        BlockRef::ToolUse(_) => out.push_str("{\"type\":\"text\",\"text\":\"\"}"),
    }
}

fn write_result(out: &mut String, result: &ResultRef<'_>, marker: Option<&str>) {
    out.push_str("{\"type\":\"tool_result\",\"tool_use_id\":");
    write_escaped(out, result.tool_use_id);
    out.push_str(",\"content\":");
    write_escaped(out, result.text);
    out.push_str(",\"is_error\":");
    out.push_str(if result.is_error { "true" } else { "false" });
    push_cache_control(out, marker);
    out.push('}');
}

/// Pi's tool conversion: name, description, `eager_input_streaming`, then an input schema reduced to
/// `type`, `properties`, `required` (plus `additionalProperties`, `$schema`, `$defs` and
/// `definitions` when the schema has them).
fn write_tool(out: &mut String, tool: &ToolSpec, marker: Option<&str>) {
    out.push_str("{\"name\":");
    write_escaped(out, tool.name.as_str());
    out.push_str(",\"description\":");
    write_escaped(out, tool.description.as_str());
    out.push_str(
        ",\"eager_input_streaming\":true,\"input_schema\":{\"type\":\"object\",\"properties\":",
    );
    match tool.input_schema.get("properties") {
        Some(properties) => write_json(out, properties),
        None => out.push_str("{}"),
    }
    out.push_str(",\"required\":");
    match tool.input_schema.get("required") {
        Some(required) => write_json(out, required),
        None => out.push_str("[]"),
    }
    for key in ["additionalProperties", "$schema", "$defs", "definitions"] {
        if let Some(value) = tool.input_schema.get(key) {
            out.push(',');
            write_escaped(out, key);
            out.push(':');
            write_json(out, value);
        }
    }
    out.push('}');
    push_cache_control(out, marker);
    out.push('}');
}
