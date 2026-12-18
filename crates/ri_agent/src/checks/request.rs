//! Request bodies and HTTP framing: replay rules, cache markers, thinking settings, headers.

use ri_json::Json;
use ri_wire::url::Url;

use crate::anthropic::config::{
    CacheRetention, DEFAULT_MAX_TOKENS, Effort, RequestConfig, Thinking,
};
use crate::anthropic::http::{
    API_VERSION, Auth, build_http_request, request_headers, request_target, user_agent,
};
use crate::anthropic::request::build_request_body;
use crate::checks::support::{assistant, expect, expect_eq, expect_text};
use crate::tool_specs::{ToolSpec, builtin_tools};
use crate::types::{AssistantMessage, Block, Message, StopReason, ToolResult};

pub const NAMES: &[&str] = &[
    "request_thinking_blocks_replayed",
    "request_cache_control_one_message",
    "request_cache_control_two_messages",
    "request_cache_control_many_messages",
    "request_cache_retention_settings",
    "request_orphaned_tool_calls",
    "request_dropped_error_messages",
    "request_blank_text_dropped",
    "request_thinking_settings",
    "request_default_max_tokens",
    "request_tools_and_system",
    "request_long_conversation",
    "request_headers",
    "request_http_bytes",
    "request_errors_hide_secrets",
];

pub fn run(name: &str) -> Option<Result<(), String>> {
    let result = match name {
        "request_thinking_blocks_replayed" => check_thinking_blocks_replayed(),
        "request_cache_control_one_message" => check_cache_control_one_message(),
        "request_cache_control_two_messages" => check_cache_control_two_messages(),
        "request_cache_control_many_messages" => check_cache_control_many_messages(),
        "request_cache_retention_settings" => check_cache_retention_settings(),
        "request_orphaned_tool_calls" => check_orphaned_tool_calls(),
        "request_dropped_error_messages" => check_dropped_error_messages(),
        "request_blank_text_dropped" => check_blank_text_dropped(),
        "request_thinking_settings" => check_thinking_settings(),
        "request_default_max_tokens" => check_default_max_tokens(),
        "request_tools_and_system" => check_tools_and_system(),
        "request_long_conversation" => check_long_conversation(),
        "request_headers" => check_headers(),
        "request_http_bytes" => check_http_bytes(),
        "request_errors_hide_secrets" => check_errors_hide_secrets(),
        _ => return None,
    };
    Some(result)
}

/// A config with no system prompt and thinking omitted, so bodies show only `messages`.
fn bare_config() -> RequestConfig {
    let mut config = RequestConfig::new("m", "");
    config.max_tokens = 100;
    config.thinking = Thinking::Omitted;
    config
}

/// The body for `messages` with no tools and the bare config.
fn body(messages: &[Message]) -> String {
    build_request_body(&bare_config(), &[], messages)
}

fn wrap(messages_json: &str) -> String {
    format!(r#"{{"model":"m","messages":{messages_json},"max_tokens":100,"stream":true}}"#)
}

fn call(id: &str, name: &str, arguments: &str) -> Block {
    Block::ToolCall {
        id: id.to_string(),
        name: name.to_string(),
        arguments: ri_json::parse_str(arguments).unwrap_or(Json::Null),
        arguments_error: None,
    }
}

fn result(id: &str, text: &str, is_error: bool) -> Message {
    Message::ToolResult(ToolResult {
        tool_call_id: id.to_string(),
        tool_name: String::from("read"),
        text: text.to_string(),
        is_error,
    })
}

fn user(text: &str) -> Message {
    Message::User(text.to_string())
}

fn reply(blocks: Vec<Block>, stop: StopReason) -> Message {
    Message::Assistant(assistant(blocks, stop))
}

fn check_thinking_blocks_replayed() -> Result<(), String> {
    let messages = vec![
        user("Q"),
        reply(
            vec![
                Block::Thinking {
                    text: String::new(),
                    signature: String::from("sig-empty-text"),
                },
                Block::Thinking {
                    text: String::from("visible"),
                    signature: String::from("sig-2"),
                },
                Block::Thinking {
                    text: String::from("unsigned"),
                    signature: String::new(),
                },
                Block::Thinking {
                    text: String::from("  "),
                    signature: String::from("   "),
                },
                Block::RedactedThinking {
                    data: String::from("b3BhcXVl"),
                },
                Block::Text(String::from("Answer")),
            ],
            StopReason::Stop,
        ),
        user("Next"),
    ];
    let expected = wrap(concat!(
        r#"[{"role":"user","content":[{"type":"text","text":"Q"}]},"#,
        r#"{"role":"assistant","content":["#,
        r#"{"type":"thinking","thinking":"","signature":"sig-empty-text"},"#,
        r#"{"type":"thinking","thinking":"visible","signature":"sig-2"},"#,
        r#"{"type":"text","text":"unsigned"},"#,
        r#"{"type":"redacted_thinking","data":"b3BhcXVl"},"#,
        r#"{"type":"text","text":"Answer"}]},"#,
        r#"{"role":"user","content":[{"type":"text","text":"Next","cache_control":{"type":"ephemeral"}}]}]"#
    ));
    expect_text(
        "body",
        expected.as_str(),
        body(messages.as_slice()).as_str(),
    )
}

fn check_cache_control_one_message() -> Result<(), String> {
    let expected = wrap(
        r#"[{"role":"user","content":[{"type":"text","text":"Hi","cache_control":{"type":"ephemeral"}}]}]"#,
    );
    expect_text("body", expected.as_str(), body(&[user("Hi")]).as_str())
}

fn check_cache_control_two_messages() -> Result<(), String> {
    // The last message is the assistant's: no message carries a marker.
    let messages = vec![
        user("Hi"),
        reply(vec![Block::Text(String::from("Hello"))], StopReason::Stop),
    ];
    let expected = wrap(concat!(
        r#"[{"role":"user","content":[{"type":"text","text":"Hi"}]},"#,
        r#"{"role":"assistant","content":[{"type":"text","text":"Hello"}]}]"#
    ));
    expect_text(
        "body",
        expected.as_str(),
        body(messages.as_slice()).as_str(),
    )
}

fn check_cache_control_many_messages() -> Result<(), String> {
    let messages = vec![
        user("Go"),
        reply(
            vec![call("t1", "read", r#"{"path":"a"}"#)],
            StopReason::ToolUse,
        ),
        result("t1", "A", false),
        reply(
            vec![
                Block::Text(String::from("Two more.")),
                call("t2", "read", r#"{"path":"b"}"#),
                call("t3", "bash", r#"{"command":"ls"}"#),
            ],
            StopReason::ToolUse,
        ),
        result("t2", "B", false),
        result("t3", "boom", true),
    ];
    let expected = wrap(concat!(
        r#"[{"role":"user","content":[{"type":"text","text":"Go"}]},"#,
        r#"{"role":"assistant","content":[{"type":"tool_use","id":"t1","name":"read","input":{"path":"a"}}]},"#,
        r#"{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","content":"A","is_error":false}]},"#,
        r#"{"role":"assistant","content":[{"type":"text","text":"Two more."},{"type":"tool_use","id":"t2","name":"read","input":{"path":"b"}},{"type":"tool_use","id":"t3","name":"bash","input":{"command":"ls"}}]},"#,
        r#"{"role":"user","content":[{"type":"tool_result","tool_use_id":"t2","content":"B","is_error":false},{"type":"tool_result","tool_use_id":"t3","content":"boom","is_error":true,"cache_control":{"type":"ephemeral"}}]}]"#
    ));
    let built = body(messages.as_slice());
    expect_text("body", expected.as_str(), built.as_str())?;
    let full = build_request_body(
        &RequestConfig::new("m", "S"),
        builtin_tools().as_slice(),
        messages.as_slice(),
    );
    expect_eq(
        "cache markers with system and tools",
        &3usize,
        &full.matches("cache_control").count(),
    )
}

fn check_cache_retention_settings() -> Result<(), String> {
    let mut config = RequestConfig::new("m", "S");
    config.thinking = Thinking::Omitted;
    config.cache = CacheRetention::Long;
    let tools = vec![builtin_tools().remove(0)];
    let long = build_request_body(&config, tools.as_slice(), &[user("Hi")]);
    expect_eq(
        "long markers",
        &3usize,
        &long
            .matches(r#""cache_control":{"type":"ephemeral","ttl":"1h"}"#)
            .count(),
    )?;
    config.cache = CacheRetention::None;
    let none = build_request_body(&config, tools.as_slice(), &[user("Hi")]);
    expect("no markers", !none.contains("cache_control"))
}

fn check_orphaned_tool_calls() -> Result<(), String> {
    let messages = vec![
        user("Go"),
        reply(
            vec![call("t1", "read", "{}"), call("t2", "read", "{}")],
            StopReason::ToolUse,
        ),
        result("t1", "A", false),
        user("Interrupt"),
        reply(vec![call("t3", "bash", "{}")], StopReason::ToolUse),
    ];
    let expected = wrap(concat!(
        r#"[{"role":"user","content":[{"type":"text","text":"Go"}]},"#,
        r#"{"role":"assistant","content":[{"type":"tool_use","id":"t1","name":"read","input":{}},{"type":"tool_use","id":"t2","name":"read","input":{}}]},"#,
        r#"{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","content":"A","is_error":false},{"type":"tool_result","tool_use_id":"t2","content":"No result provided","is_error":true}]},"#,
        r#"{"role":"user","content":[{"type":"text","text":"Interrupt"}]},"#,
        r#"{"role":"assistant","content":[{"type":"tool_use","id":"t3","name":"bash","input":{}}]},"#,
        r#"{"role":"user","content":[{"type":"tool_result","tool_use_id":"t3","content":"No result provided","is_error":true,"cache_control":{"type":"ephemeral"}}]}]"#
    ));
    expect_text(
        "body",
        expected.as_str(),
        body(messages.as_slice()).as_str(),
    )
}

fn check_dropped_error_messages() -> Result<(), String> {
    let mut failed = assistant(
        vec![
            Block::Text(String::from("partial")),
            call("t9", "read", "{}"),
        ],
        StopReason::Error,
    );
    failed.error_message = Some(String::from("boom"));
    let aborted = AssistantMessage::aborted("stopped");
    let messages = vec![
        user("A"),
        Message::Assistant(failed),
        Message::Assistant(aborted),
        user("B"),
    ];
    let expected = wrap(concat!(
        r#"[{"role":"user","content":[{"type":"text","text":"A"}]},"#,
        r#"{"role":"user","content":[{"type":"text","text":"B","cache_control":{"type":"ephemeral"}}]}]"#
    ));
    expect_text(
        "body",
        expected.as_str(),
        body(messages.as_slice()).as_str(),
    )
}

fn check_blank_text_dropped() -> Result<(), String> {
    let messages = vec![
        user("Q"),
        reply(
            vec![Block::Text(String::from(" \n")), Block::Text(String::new())],
            StopReason::Stop,
        ),
        user("\u{00A0}\t"),
        reply(
            vec![
                Block::Text(String::from("  kept  ")),
                Block::Text(String::from("\n")),
            ],
            StopReason::Stop,
        ),
    ];
    let expected = wrap(concat!(
        r#"[{"role":"user","content":[{"type":"text","text":"Q"}]},"#,
        r#"{"role":"assistant","content":[{"type":"text","text":"  kept  "}]}]"#
    ));
    expect_text(
        "body",
        expected.as_str(),
        body(messages.as_slice()).as_str(),
    )
}

fn check_thinking_settings() -> Result<(), String> {
    let mut config = RequestConfig::new("claude-opus-5", "S");
    config.max_tokens = 1000;
    config.cache = CacheRetention::None;
    let tools: Vec<ToolSpec> = Vec::new();
    let prefix = r#"{"model":"claude-opus-5","messages":[{"role":"user","content":[{"type":"text","text":"Hi"}]}],"max_tokens":1000,"stream":true,"system":[{"type":"text","text":"S"}]"#;
    let cases: Vec<(Thinking, &str)> = vec![
        (Thinking::Disabled, r#","thinking":{"type":"disabled"}}"#),
        (
            Thinking::Adaptive { effort: None },
            r#","thinking":{"type":"adaptive"}}"#,
        ),
        (
            Thinking::Adaptive {
                effort: Some(Effort::Low),
            },
            r#","thinking":{"type":"adaptive"},"output_config":{"effort":"low"}}"#,
        ),
        (
            Thinking::Adaptive {
                effort: Some(Effort::Medium),
            },
            r#","thinking":{"type":"adaptive"},"output_config":{"effort":"medium"}}"#,
        ),
        (
            Thinking::Adaptive {
                effort: Some(Effort::High),
            },
            r#","thinking":{"type":"adaptive"},"output_config":{"effort":"high"}}"#,
        ),
        (
            Thinking::Adaptive {
                effort: Some(Effort::XHigh),
            },
            r#","thinking":{"type":"adaptive"},"output_config":{"effort":"xhigh"}}"#,
        ),
        (
            Thinking::Adaptive {
                effort: Some(Effort::Max),
            },
            r#","thinking":{"type":"adaptive"},"output_config":{"effort":"max"}}"#,
        ),
        (Thinking::Omitted, "}"),
    ];
    for (thinking, tail) in cases {
        config.thinking = thinking;
        let expected = format!("{prefix}{tail}");
        let built = build_request_body(&config, tools.as_slice(), &[user("Hi")]);
        expect_text(
            format!("{thinking:?}").as_str(),
            expected.as_str(),
            built.as_str(),
        )?;
    }
    // With tools, thinking and output_config follow them.
    config.thinking = Thinking::Adaptive {
        effort: Some(Effort::High),
    };
    let with_tools = build_request_body(&config, builtin_tools().as_slice(), &[user("Hi")]);
    expect(
        "after tools",
        with_tools
            .ends_with(r#"}}],"thinking":{"type":"adaptive"},"output_config":{"effort":"high"}}"#),
    )
}

fn check_default_max_tokens() -> Result<(), String> {
    let config = RequestConfig::new("m", "");
    expect_eq("default", &64000u64, &config.max_tokens)?;
    expect_eq("constant", &64000u64, &DEFAULT_MAX_TOKENS)?;
    let built = build_request_body(&config, &[], &[user("x")]);
    expect("in body", built.contains(r#","max_tokens":64000,"#))
}

fn check_tools_and_system() -> Result<(), String> {
    let tools = builtin_tools();
    let names: Vec<&str> = tools.iter().map(|t: &ToolSpec| t.name.as_str()).collect();
    expect_eq("tool order", &vec!["read", "bash", "edit", "write"], &names)?;
    let mut config = RequestConfig::new("m", "line1\n\"quoted\"");
    config.thinking = Thinking::Omitted;
    let built = build_request_body(&config, tools.as_slice(), &[user("x")]);
    expect(
        "system block",
        built.contains(r#""system":[{"type":"text","text":"line1\n\"quoted\"","cache_control":{"type":"ephemeral"}}],"tools":[{"name":"read","description":"#),
    )?;
    expect_eq(
        "eager streaming per tool",
        &4usize,
        &built
            .matches(
                r#""eager_input_streaming":true,"input_schema":{"type":"object","properties":"#,
            )
            .count(),
    )?;
    let parsed =
        ri_json::parse_str(built.as_str()).map_err(|e: ri_json::JsonError| e.to_string())?;
    let last_tool = parsed
        .get("tools")
        .and_then(|t: &Json| t.at(3))
        .ok_or("no fourth tool")?;
    expect(
        "marker on last tool",
        last_tool.get("cache_control").is_some(),
    )?;
    let first_tool = parsed
        .get("tools")
        .and_then(|t: &Json| t.at(0))
        .ok_or("no first tool")?;
    expect(
        "no marker on first tool",
        first_tool.get("cache_control").is_none(),
    )
}

fn check_long_conversation() -> Result<(), String> {
    let mut messages: Vec<Message> = vec![user("start")];
    for turn in 0..3000 {
        let id = format!("t{turn}");
        messages.push(reply(
            vec![call(id.as_str(), "bash", r#"{"command":"echo"}"#)],
            StopReason::ToolUse,
        ));
        messages.push(result(id.as_str(), "ok", false));
    }
    let built = body(messages.as_slice());
    expect_eq(
        "tool_use blocks",
        &3000usize,
        &built.matches(r#""type":"tool_use""#).count(),
    )?;
    expect_eq("markers", &1usize, &built.matches("cache_control").count())?;
    expect("parses", ri_json::parse_str(built.as_str()).is_ok())
}

fn check_headers() -> Result<(), String> {
    let key = request_headers(
        &Auth::ApiKey(String::from("sk-test")),
        "ri/0.0.1",
        "api.anthropic.com",
    );
    let expected_key: Vec<(String, String)> = vec![
        (String::from("host"), String::from("api.anthropic.com")),
        (
            String::from("anthropic-version"),
            String::from("2026-10-21"),
        ),
        (String::from("x-api-key"), String::from("sk-test")),
        (
            String::from("content-type"),
            String::from("application/json"),
        ),
        (String::from("accept"), String::from("text/event-stream")),
        (String::from("user-agent"), String::from("ri/0.0.1")),
        (String::from("connection"), String::from("close")),
    ];
    expect_eq("api key headers", &expected_key, &key)?;
    expect_eq("version", &"2026-10-21", &API_VERSION)?;
    let bearer = request_headers(&Auth::Bearer(String::from("tok")), "ri/0.0.1", "h");
    expect(
        "bearer header",
        bearer.contains(&(String::from("authorization"), String::from("Bearer tok"))),
    )?;
    expect(
        "no x-api-key with bearer",
        !bearer.iter().any(|h: &(String, String)| h.0 == "x-api-key"),
    )?;
    expect(
        "no stainless",
        !key.iter()
            .any(|h: &(String, String)| h.0.starts_with("x-stainless")),
    )?;
    expect_eq(
        "user agent",
        &String::from("ri/1.2.3"),
        &user_agent("1.2.3"),
    )?;
    let root =
        Url::parse("https://api.anthropic.com").map_err(|e: ri_wire::Error| e.to_string())?;
    expect_eq(
        "target",
        &String::from("/v1/messages"),
        &request_target(&root),
    )?;
    let prefixed =
        Url::parse("http://127.0.0.1:8080/proxy/").map_err(|e: ri_wire::Error| e.to_string())?;
    expect_eq(
        "target under a path",
        &String::from("/proxy/v1/messages"),
        &request_target(&prefixed),
    )
}

fn check_http_bytes() -> Result<(), String> {
    let url = Url::parse("http://127.0.0.1:8080").map_err(|e: ri_wire::Error| e.to_string())?;
    let bytes = build_http_request(&url, &Auth::ApiKey(String::from("k")), "ri/0.0.1", "{}")
        .map_err(|e: ri_wire::Error| e.to_string())?;
    let expected = concat!(
        "POST /v1/messages HTTP/1.1\r\n",
        "host: 127.0.0.1:8080\r\n",
        "anthropic-version: 2026-10-21\r\n",
        "x-api-key: k\r\n",
        "content-type: application/json\r\n",
        "accept: text/event-stream\r\n",
        "user-agent: ri/0.0.1\r\n",
        "connection: close\r\n",
        "content-length: 2\r\n",
        "\r\n",
        "{}"
    );
    expect_text(
        "request",
        expected,
        String::from_utf8_lossy(bytes.as_slice()).as_ref(),
    )
}

fn check_errors_hide_secrets() -> Result<(), String> {
    let url = Url::parse("http://h").map_err(|e: ri_wire::Error| e.to_string())?;
    for auth in [
        Auth::ApiKey(String::from("sk-secret\r\nx: y")),
        Auth::Bearer(String::from("tok-secret\n")),
    ] {
        match build_http_request(&url, &auth, "ri/0.0.1", "{}") {
            Ok(_) => {
                return Err(String::from(
                    "a header value with a line break was accepted",
                ));
            }
            Err(error) => {
                let text = error.to_string();
                expect(
                    format!("no secret in {text:?}").as_str(),
                    !text.contains("secret"),
                )?;
            }
        }
    }
    Ok(())
}
