//! Checks for argument parsing.

use crate::args::Options;
use crate::args::Thinking;
use crate::args::help_text;
use crate::args::parse_args;
use crate::checks::support::expect;
use crate::checks::support::expect_eq;
use crate::checks::support::strings;

fn parse(items: &[&str]) -> Result<Options, String> {
    parse_args(strings(items).as_slice())
}

pub fn check_defaults() -> Result<(), String> {
    let options: Options = parse(&[])?;
    expect("no arguments give the default options", options == Options::default())?;
    let options: Options = parse(&["-p", "--no-session", "hello"])?;
    expect("-p and --no-session change nothing", options.messages == strings(&["hello"]))?;
    expect("help is off by default", !options.help && !options.version)
}

pub fn check_values_and_inline_values() -> Result<(), String> {
    let options: Options = parse(&[
        "--model",
        "claude-haiku-5-5",
        "--api-key=secret",
        "--base-url",
        "http://127.0.0.1:8080",
        "--max-tokens=1234",
        "--system-prompt",
        "You are terse.",
        "--append-system-prompt=More.",
        "-nc",
        "--no-tools",
        "--provider",
        "anthropic",
        "--mode=text",
    ])?;
    expect_eq("model", options.model.as_deref().unwrap_or(""), "claude-haiku-5-5")?;
    expect_eq("api key", options.api_key.as_deref().unwrap_or(""), "secret")?;
    expect_eq("base url", options.base_url.as_deref().unwrap_or(""), "http://127.0.0.1:8080")?;
    expect("max tokens", options.max_tokens == Some(1234u64))?;
    expect_eq("system prompt", options.system_prompt.as_deref().unwrap_or(""), "You are terse.")?;
    expect_eq("append", options.append_system_prompt.as_deref().unwrap_or(""), "More.")?;
    expect("flags", options.no_context_files && options.no_tools)?;
    // An inline value may itself contain "=".
    let options: Options = parse(&["--system-prompt=a=b"])?;
    expect_eq("inline value with =", options.system_prompt.as_deref().unwrap_or(""), "a=b")
}

pub fn check_positionals_and_files() -> Result<(), String> {
    let options: Options = parse(&["@notes.md", "first", "@src/main.rs", "second", "@", "-"])?;
    expect("file arguments", options.file_args == strings(&["notes.md", "src/main.rs"]))?;
    expect("messages keep order; a bare @ or - is a message", options.messages == strings(&["first", "second", "@", "-"]))?;
    // After "--" nothing is an option or a file.
    let options: Options = parse(&["--model", "m", "--", "--help", "-nc", "text"])?;
    expect("-- ends the options", !options.help && !options.no_context_files)?;
    expect("arguments after -- are messages", options.messages == strings(&["--help", "-nc", "text"]))?;
    let options: Options = parse(&["--", "@not-a-flag"])?;
    expect("@file still works after --", options.file_args == strings(&["not-a-flag"]))
}

pub fn check_thinking_levels() -> Result<(), String> {
    let cases: [(&str, Thinking); 7] = [
        ("off", Thinking::Off),
        ("minimal", Thinking::Level(String::from("low"))),
        ("low", Thinking::Level(String::from("low"))),
        ("medium", Thinking::Level(String::from("medium"))),
        ("high", Thinking::Level(String::from("high"))),
        ("xhigh", Thinking::Level(String::from("xhigh"))),
        ("max", Thinking::Level(String::from("max"))),
    ];
    for (text, expected) in &cases {
        let options: Options = parse(&["--thinking", text])?;
        if options.thinking.as_ref() != Some(expected) {
            return Err(format!("--thinking {text}: got {:?}", options.thinking));
        }
    }
    expect("an unknown level is refused", parse(&["--thinking", "extreme"]).is_err())
}

pub fn check_tool() -> Result<(), String> {
    let options: Options = parse(&["--tool", "read", "{\"path\":\"a.txt\"}"])?;
    let Some((name, json)) = options.tool else {
        return Err(String::from("--tool was not recorded"));
    };
    expect_eq("tool name", name.as_str(), "read")?;
    expect_eq("tool json", json.as_str(), "{\"path\":\"a.txt\"}")?;
    expect("--tool without json is refused", parse(&["--tool", "read"]).is_err())
}

pub fn check_errors() -> Result<(), String> {
    let cases: [(&[&str], &str); 8] = [
        (&["--frobnicate"], "Unknown option: --frobnicate"),
        (&["-x"], "Unknown option: -x"),
        (&["--model"], "--model needs a value"),
        (&["--max-tokens", "0"], "--max-tokens needs a positive whole number, got \"0\""),
        (&["--max-tokens", "ten"], "--max-tokens needs a positive whole number, got \"ten\""),
        (&["--provider", "openai"], "Unsupported provider \"openai\". ri only supports \"anthropic\" so far."),
        (&["--mode", "json"], "Unsupported mode \"json\". ri only has print mode so far."),
        (&["--tool"], "--tool needs a value"),
    ];
    for (arguments, expected) in &cases {
        match parse(arguments) {
            Ok(_) => return Err(format!("{arguments:?} should have been refused")),
            Err(message) => expect_eq("error text", message.as_str(), expected)?,
        }
    }
    Ok(())
}

pub fn check_help_mentions_every_option() -> Result<(), String> {
    let help: String = help_text();
    let options: [&str; 12] = [
        "--model",
        "--api-key",
        "--base-url",
        "--max-tokens",
        "--thinking",
        "--system-prompt",
        "--append-system-prompt",
        "--no-context-files",
        "--no-tools",
        "--tool",
        "--help",
        "--version",
    ];
    for option in &options {
        if !help.contains(option) {
            return Err(format!("the help text does not mention {option}"));
        }
    }
    expect("the help text ends with a newline", help.ends_with('\n'))
}
