//! The transcript as it is replayed to the model: Pi's `transformMessages`
//! (`packages/ai/src/api/transform-messages.ts`) followed by the grouping of `convertMessages`
//! (`anthropic-messages.ts`), done over borrowed messages so a long transcript is never copied.
//!
//! Kept from Pi:
//! - an assistant message that stopped with `Error` or `Aborted` is dropped;
//! - a tool call left without a result (at the next assistant or user message, or at the end) gets a
//!   synthetic `"No result provided"` error result, after the real results of that batch;
//! - consecutive tool results become one user message;
//! - a user message whose text is blank, a blank text block, and a thinking block with neither a
//!   signature nor text are not sent (the API rejects empty text blocks); an assistant message left
//!   with no blocks is not sent;
//! - a thinking block with a signature is sent as `thinking` even when its text is empty (the default
//!   display mode returns empty text), one without a signature as plain text, `redacted_thinking`
//!   as received. Nothing else is dropped or reordered.
//!
//! Not ported: cross-model rewriting (Ri talks to one model per run), images.

use crate::js::number::trim_js_whitespace;
use crate::types::{AssistantMessage, Block, Message, StopReason};

/// One tool result in a replayed user message.
pub struct ResultRef<'a> {
    pub tool_use_id: &'a str,
    pub text: &'a str,
    pub is_error: bool,
}

/// How one assistant block is sent.
pub enum BlockRef<'a> {
    Text(&'a str),
    Thinking { text: &'a str, signature: &'a str },
    Redacted(&'a str),
    ToolUse(&'a Block),
}

/// One message of the request's `messages` array.
pub enum Param<'a> {
    User(&'a str),
    Assistant(Vec<BlockRef<'a>>),
    ToolResults(Vec<ResultRef<'a>>),
}

const NO_RESULT: &str = "No result provided";

/// The request's messages for `messages`, in order.
pub fn replay_params(messages: &[Message]) -> Vec<Param<'_>> {
    let mut params: Vec<Param<'_>> = Vec::with_capacity(messages.len());
    let mut pending: Vec<&str> = Vec::new();
    let mut answered: Vec<&str> = Vec::new();
    for message in messages {
        match message {
            Message::User(text) => {
                close_pending(&mut params, &mut pending, &mut answered);
                if !trim_js_whitespace(text.as_str()).is_empty() {
                    params.push(Param::User(text.as_str()));
                }
            }
            Message::Assistant(assistant) => {
                close_pending(&mut params, &mut pending, &mut answered);
                if matches!(
                    assistant.stop_reason,
                    StopReason::Error | StopReason::Aborted
                ) {
                    continue;
                }
                let ids = tool_call_ids(assistant);
                if !ids.is_empty() {
                    pending = ids;
                    answered.clear();
                }
                let blocks = assistant_blocks(assistant);
                if !blocks.is_empty() {
                    params.push(Param::Assistant(blocks));
                }
            }
            Message::ToolResult(result) => {
                answered.push(result.tool_call_id.as_str());
                push_result(
                    &mut params,
                    ResultRef {
                        tool_use_id: result.tool_call_id.as_str(),
                        text: result.text.as_str(),
                        is_error: result.is_error,
                    },
                );
            }
        }
    }
    close_pending(&mut params, &mut pending, &mut answered);
    params
}

fn tool_call_ids(assistant: &AssistantMessage) -> Vec<&str> {
    let mut ids: Vec<&str> = Vec::new();
    for block in &assistant.blocks {
        if let Block::ToolCall { id, .. } = block {
            ids.push(id.as_str());
        }
    }
    ids
}

fn close_pending<'a>(
    params: &mut Vec<Param<'a>>,
    pending: &mut Vec<&'a str>,
    answered: &mut Vec<&'a str>,
) {
    for id in pending.iter() {
        if !answered.contains(id) {
            push_result(
                params,
                ResultRef {
                    tool_use_id: id,
                    text: NO_RESULT,
                    is_error: true,
                },
            );
        }
    }
    pending.clear();
    answered.clear();
}

/// Appends to the trailing tool-result message, or starts one.
fn push_result<'a>(params: &mut Vec<Param<'a>>, result: ResultRef<'a>) {
    if let Some(Param::ToolResults(results)) = params.last_mut() {
        results.push(result);
        return;
    }
    params.push(Param::ToolResults(vec![result]));
}

fn assistant_blocks(assistant: &AssistantMessage) -> Vec<BlockRef<'_>> {
    let mut blocks: Vec<BlockRef<'_>> = Vec::with_capacity(assistant.blocks.len());
    for block in &assistant.blocks {
        match block {
            Block::Text(text) => {
                if !trim_js_whitespace(text.as_str()).is_empty() {
                    blocks.push(BlockRef::Text(text.as_str()));
                }
            }
            Block::Thinking { text, signature } => {
                if !trim_js_whitespace(signature.as_str()).is_empty() {
                    blocks.push(BlockRef::Thinking {
                        text: text.as_str(),
                        signature: signature.as_str(),
                    });
                } else if !trim_js_whitespace(text.as_str()).is_empty() {
                    blocks.push(BlockRef::Text(text.as_str()));
                }
            }
            Block::RedactedThinking { data } => blocks.push(BlockRef::Redacted(data.as_str())),
            Block::ToolCall { .. } => blocks.push(BlockRef::ToolUse(block)),
        }
    }
    blocks
}
