//! The system prompt, built as Pi's `buildSystemPrompt` (`packages/coding-agent/src/core/system-prompt.ts`)
//! builds it: named sections in a fixed order, every section but the preamble wrapped as
//! `<name>\n...\n</name>`, joined with blank lines.
//!
//! Deliberate differences from Pi, all checked against the recordings:
//! - the preamble names the harness `ri` instead of `pi`;
//! - the bash guideline says `RI_*` environment variables instead of `PI_*`, because Ri exports
//!   `RI_*` to its tools;
//! - there is no `<docs>` section: it points at Pi's installed README, docs and examples, which do
//!   not exist for Ri.
//!
//! Not ported: skills and extension-defined sections (Ri has neither), hidden tools.

use crate::tool_specs::ToolSpec;

/// A context file (AGENTS.md and the like), already read by the caller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContextFile {
    pub path: String,
    pub content: String,
}

/// The model the prompt is sent to, for the `<model>` section.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelInfo {
    pub id: String,
    pub name: String,
    pub provider: String,
}

/// Everything the prompt is built from.
pub struct PromptInput<'a> {
    /// The active tools, in order.
    pub tools: &'a [ToolSpec],
    /// `--system-prompt`: replaces the preamble and drops the tools and rules sections.
    pub custom_prompt: Option<&'a str>,
    /// `--append-system-prompt`: the `<addendum>` section.
    pub append_prompt: Option<&'a str>,
    pub context_files: &'a [ContextFile],
    pub model: Option<&'a ModelInfo>,
    pub cwd: &'a str,
}

const PREAMBLE: &str = "You are a coding assistant running inside ri, a coding agent harness. Help users inspect files, run commands, and modify code.";

/// The complete system prompt text.
pub fn build_system_prompt(input: &PromptInput<'_>) -> String {
    let names: Vec<&str> = input
        .tools
        .iter()
        .map(|tool: &ToolSpec| tool.name.as_str())
        .collect();
    let mut parts: Vec<String> = Vec::new();
    match non_empty(input.custom_prompt) {
        Some(custom) => parts.push(custom.to_string()),
        None => {
            parts.push(PREAMBLE.to_string());
            parts.push(wrap("tools", tools_section(names.as_slice()).as_str()));
            parts.push(wrap("rules", rules_section(names.as_slice()).as_str()));
        }
    }
    if let Some(append) = non_empty(input.append_prompt) {
        parts.push(wrap("addendum", append));
    }
    if !input.context_files.is_empty() {
        parts.push(wrap(
            "project_context",
            project_context(input.context_files).as_str(),
        ));
    }
    if let Some(model) = input.model {
        parts.push(wrap("model", model_line(model).as_str()));
    }
    parts.push(wrap("cwd", input.cwd.replace('\\', "/").as_str()));
    let kept: Vec<String> = parts
        .into_iter()
        .filter(|part: &String| !part.is_empty())
        .collect();
    kept.join("\n\n")
}

/// Pi's `renderModel`: the id is left out when it equals the display name.
pub fn model_line(model: &ModelInfo) -> String {
    if model.name == model.id {
        format!(
            "You are powered by the model {} (provider: {}).",
            model.name, model.provider
        )
    } else {
        format!(
            "You are powered by the model {} (id: {}, provider: {}).",
            model.name, model.id, model.provider
        )
    }
}

fn non_empty(text: Option<&str>) -> Option<&str> {
    match text {
        Some(value) if !value.is_empty() => Some(value),
        _ => None,
    }
}

fn wrap(name: &str, content: &str) -> String {
    format!("<{name}>\n{content}\n</{name}>")
}

/// The one-line description of a built-in tool in the `<tools>` section.
fn tool_snippet(name: &str) -> Option<&'static str> {
    match name {
        "read" => Some("Read file contents"),
        "bash" => Some("Execute bash commands (ls, grep, find, etc.)"),
        "edit" => Some(
            "Make precise file edits with exact text replacement, including multiple disjoint edits in one call",
        ),
        "write" => Some("Create or overwrite files"),
        _ => None,
    }
}

/// The rules a built-in tool contributes.
fn tool_guidelines(name: &str) -> &'static [&'static str] {
    match name {
        "read" => &["Use read to examine files instead of cat or sed."],
        "bash" => {
            &["You can inspect RI_* environment variables for current model and session details."]
        }
        "edit" => &[
            "Use edit for targeted changes. Batch changes to one file in a single call.",
            "Each edits[].oldText must exactly and uniquely match the original file. Keep matches short and non-overlapping; merge nearby changes without including large unchanged regions.",
        ],
        "write" => &["Use write only for new files or complete rewrites."],
        _ => &[],
    }
}

fn tools_section(names: &[&str]) -> String {
    let mut lines: Vec<String> = Vec::new();
    for name in names {
        if let Some(snippet) = tool_snippet(name) {
            lines.push(format!("- {name}: {snippet}"));
        }
    }
    let listed = if lines.is_empty() {
        String::from("(none)")
    } else {
        lines.join("\n")
    };
    format!("{listed}\n\nAdditional tools may be available.")
}

fn rules_section(names: &[&str]) -> String {
    let mut rules: Vec<String> = Vec::new();
    let has = |wanted: &str| names.contains(&wanted);
    let (bash, powershell) = (has("bash"), has("powershell"));
    if (bash || powershell) && !has("grep") && !has("find") && !has("ls") {
        let rule = if bash && powershell {
            "Use bash or PowerShell for file operations like listing, searching, and finding files"
        } else if powershell {
            "Use PowerShell for file operations like listing, searching, and finding files"
        } else {
            "Use bash for file operations like ls, rg, find"
        };
        add_rule(&mut rules, rule);
    }
    for name in names {
        for rule in tool_guidelines(name) {
            add_rule(&mut rules, rule);
        }
    }
    add_rule(&mut rules, "Be concise in your responses");
    add_rule(
        &mut rules,
        "Show file paths clearly when working with files",
    );
    let lines: Vec<String> = rules
        .iter()
        .map(|rule: &String| format!("- {rule}"))
        .collect();
    lines.join("\n")
}

/// Rules are trimmed and de-duplicated, keeping the first occurrence.
fn add_rule(rules: &mut Vec<String>, rule: &str) {
    let normalized = rule.trim();
    if normalized.is_empty()
        || rules
            .iter()
            .any(|seen: &String| seen.as_str() == normalized)
    {
        return;
    }
    rules.push(normalized.to_string());
}

fn project_context(files: &[ContextFile]) -> String {
    let mut parts: Vec<String> = vec![String::from(
        "Project-specific instructions and guidelines:",
    )];
    for file in files {
        parts.push(format!(
            "<project_instructions path=\"{}\">\n{}\n</project_instructions>",
            file.path, file.content
        ));
    }
    parts.join("\n\n")
}
