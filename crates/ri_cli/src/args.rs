//! Command-line arguments.
//!
//! The option names follow Pi's CLI (`pi [options] [@files...] [messages...]`) for the subset Ri
//! implements. `--base-url`, `--max-tokens` and `--tool` are Ri's own.

/// How much the model should think.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Thinking {
    /// Thinking is switched off. Some models reject this.
    Off,
    /// The model decides how much to think; the level is the effort to aim for.
    Level(String),
}

/// What the command line asked for.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Options {
    pub help: bool,
    pub version: bool,
    pub model: Option<String>,
    pub api_key: Option<String>,
    pub base_url: Option<String>,
    pub max_tokens: Option<u64>,
    pub thinking: Option<Thinking>,
    pub system_prompt: Option<String>,
    pub append_system_prompt: Option<String>,
    pub no_context_files: bool,
    pub no_tools: bool,
    /// `--tool NAME JSON`: run one tool without a model and print its result.
    pub tool: Option<(String, String)>,
    /// Arguments written as `@path`, without the `@`.
    pub file_args: Vec<String>,
    pub messages: Vec<String>,
}

const EFFORT_LEVELS: &[&str] = &["low", "medium", "high", "xhigh", "max"];

/// Parses the arguments after the program name.
pub fn parse_args(args: &[String]) -> Result<Options, String> {
    let mut options: Options = Options::default();
    let mut index: usize = 0;
    let mut options_ended: bool = false;

    while index < args.len() {
        let argument: &str = args[index].as_str();
        index += 1;

        if options_ended || !argument.starts_with('-') || argument == "-" {
            add_positional(&mut options, argument);
            continue;
        }
        if argument == "--" {
            options_ended = true;
            continue;
        }

        // `--name=value` carries its value inline.
        let (name, inline): (&str, Option<&str>) = match argument.split_once('=') {
            Some((name, value)) if name.starts_with("--") => (name, Some(value)),
            _ => (argument, None),
        };

        match name {
            "-h" | "--help" => options.help = true,
            "-v" | "--version" => options.version = true,
            // Print mode is the only mode, and Ri keeps no sessions yet, so these change nothing.
            "-p" | "--print" | "--no-session" => {}
            "-nc" | "--no-context-files" => options.no_context_files = true,
            "-nt" | "--no-tools" => options.no_tools = true,
            "--model" => options.model = Some(take_value(args, &mut index, name, inline)?),
            "--api-key" => options.api_key = Some(take_value(args, &mut index, name, inline)?),
            "--base-url" => options.base_url = Some(take_value(args, &mut index, name, inline)?),
            "--system-prompt" => options.system_prompt = Some(take_value(args, &mut index, name, inline)?),
            "--append-system-prompt" => {
                options.append_system_prompt = Some(take_value(args, &mut index, name, inline)?);
            }
            "--max-tokens" => {
                let text: String = take_value(args, &mut index, name, inline)?;
                options.max_tokens = Some(parse_max_tokens(text.as_str())?);
            }
            "--thinking" => {
                let text: String = take_value(args, &mut index, name, inline)?;
                options.thinking = Some(parse_thinking(text.as_str())?);
            }
            "--provider" => {
                let text: String = take_value(args, &mut index, name, inline)?;
                if text != "anthropic" {
                    return Err(format!("Unsupported provider \"{text}\". ri only supports \"anthropic\" so far."));
                }
            }
            "--mode" => {
                let text: String = take_value(args, &mut index, name, inline)?;
                if text != "text" {
                    return Err(format!("Unsupported mode \"{text}\". ri only has print mode so far."));
                }
            }
            "--tool" => {
                let tool_name: String = take_value(args, &mut index, name, inline)?;
                let Some(json) = args.get(index) else {
                    return Err(String::from("--tool needs a tool name and a JSON argument object"));
                };
                index += 1;
                options.tool = Some((tool_name, json.clone()));
            }
            _ => return Err(format!("Unknown option: {argument}")),
        }
    }

    Ok(options)
}

fn add_positional(options: &mut Options, argument: &str) {
    match argument.strip_prefix('@') {
        Some(path) if !path.is_empty() => options.file_args.push(String::from(path)),
        _ => options.messages.push(String::from(argument)),
    }
}

fn take_value(args: &[String], index: &mut usize, name: &str, inline: Option<&str>) -> Result<String, String> {
    if let Some(value) = inline {
        return Ok(String::from(value));
    }
    match args.get(*index) {
        Some(value) => {
            *index += 1;
            Ok(value.clone())
        }
        None => Err(format!("{name} needs a value")),
    }
}

fn parse_max_tokens(text: &str) -> Result<u64, String> {
    match text.parse::<u64>() {
        Ok(value) if value > 0 => Ok(value),
        _ => Err(format!("--max-tokens needs a positive whole number, got \"{text}\"")),
    }
}

fn parse_thinking(text: &str) -> Result<Thinking, String> {
    if text == "off" {
        return Ok(Thinking::Off);
    }
    // Pi's lowest level; the API has no effort below "low".
    if text == "minimal" {
        return Ok(Thinking::Level(String::from("low")));
    }
    if EFFORT_LEVELS.contains(&text) {
        return Ok(Thinking::Level(String::from(text)));
    }
    Err(format!(
        "--thinking needs one of off, minimal, low, medium, high, xhigh, max; got \"{text}\""
    ))
}

/// The text printed for `--help`.
pub fn help_text() -> String {
    let lines: [&str; 30] = [
        "ri - a small coding agent harness (a rewrite of pi in Rattle)",
        "",
        "Usage: ri [options] [@files...] [messages...]",
        "",
        "The prompt is the piped standard input, then the contents of each @file, then the first",
        "message. ri runs the agent until the model stops calling tools and prints its last reply.",
        "",
        "Options:",
        "  --model <id>                  Model to use (default: claude-opus-5-5)",
        "  --api-key <key>               API key (default: $ANTHROPIC_API_KEY, else $ANTHROPIC_AUTH_TOKEN)",
        "  --base-url <url>              API base URL (default: $ANTHROPIC_BASE_URL, else https://api.anthropic.com)",
        "  --max-tokens <n>              Output token limit per reply (default: 64000)",
        "  --thinking <level>            off, minimal, low, medium, high, xhigh or max (default: medium)",
        "  --system-prompt <text>        Replace the opening of the system prompt",
        "  --append-system-prompt <text> Add text to the system prompt",
        "  -nc, --no-context-files       Do not load AGENTS.md / CLAUDE.md files",
        "  -nt, --no-tools               Give the model no tools",
        "  --tool <name> <json>          Run one tool (read, bash, edit, write) without a model",
        "  -p, --print                   Accepted for compatibility with pi; print mode is the only mode",
        "  -h, --help                    Show this help",
        "  -v, --version                 Show the version",
        "",
        "Tools: read, bash, edit, write. There is no permission system: the model can run any",
        "shell command as you.",
        "",
        "https:// base URLs need curl on PATH. http:// base URLs are handled by ri itself.",
        "",
        "Exit status: 0 on success; 1 if the model call failed, the reply was cut off at the",
        "output limit, or the arguments were invalid.",
        "",
    ];
    lines.join("\n")
}
