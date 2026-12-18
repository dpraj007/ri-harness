//! One run of `ri`, from arguments to exit status.
//!
//! `run` takes everything it needs from an `Invocation`, so checks can drive it without touching
//! the real process environment. `invocation_from_process` builds one from the real process.

use std::fs;
use std::path::Path;
use std::path::PathBuf;

use ri_agent::agent_loop::AgentConfig;
use ri_agent::agent_loop::NoObserver;
use ri_agent::agent_loop::RunResult;
use ri_agent::agent_loop::run_agent;
use ri_agent::anthropic::config::DEFAULT_MAX_TOKENS;
use ri_agent::anthropic::config::Effort;
use ri_agent::anthropic::config::RequestConfig;
use ri_agent::anthropic::config::Thinking as RequestThinking;
use ri_agent::anthropic::http::Auth;
use ri_agent::print_mode::PrintOutput;
use ri_agent::print_mode::print_output;
use ri_agent::retry::RetrySettings;
use ri_agent::system_prompt::ContextFile as PromptContextFile;
use ri_agent::system_prompt::ModelInfo;
use ri_agent::system_prompt::PromptInput;
use ri_agent::system_prompt::build_system_prompt;
use ri_agent::tool_specs::ToolSpec;
use ri_agent::tool_specs::builtin_tools;
use ri_agent::validation::prepare_tool_call;
use ri_json::Json;
use ri_tools::ToolContext;
use ri_wire::url::Url;

use crate::args::Options;
use crate::args::Thinking;
use crate::args::help_text;
use crate::args::parse_args;
use crate::client::HttpModelClient;
use crate::client::LocalTools;
use crate::client::ThreadSleeper;
use crate::context_files::load_context_files;

pub const VERSION: &str = "0.0.1";
pub const DEFAULT_MODEL: &str = "claude-opus-5-5";
pub const DEFAULT_BASE_URL: &str = "https://api.anthropic.com";
const PROVIDER: &str = "anthropic";

/// Everything a run reads from the outside world.
pub struct Invocation {
    /// The arguments after the program name.
    pub args: Vec<String>,
    /// The environment variables.
    pub vars: Vec<(String, String)>,
    pub cwd: PathBuf,
    pub home: Option<PathBuf>,
}

/// Where piped standard input comes from. It is asked only when a prompt is being built, so that
/// `--help`, `--version` and `--tool` never wait on an input that is open but silent.
pub trait PipedInput {
    /// The piped text, or `None` if standard input is a terminal or cannot be read.
    fn ri_cli_piped_text(&mut self) -> Option<String>;
}

/// A fixed piped input, for checks and for callers that have no standard input.
pub struct FixedInput {
    pub text: Option<String>,
}

impl PipedInput for FixedInput {
    fn ri_cli_piped_text(&mut self) -> Option<String> {
        self.text.take()
    }
}

/// What a run writes and how it exits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    pub stdout: String,
    pub stderr: String,
    pub exit_code: i32,
}

fn failure(message: &str) -> Outcome {
    Outcome { stdout: String::new(), stderr: format!("ri: {message}\n"), exit_code: 1 }
}

fn variable<'a>(vars: &'a [(String, String)], name: &str) -> Option<&'a str> {
    for (key, value) in vars {
        if key == name && !value.is_empty() {
            return Some(value.as_str());
        }
    }
    None
}

/// Runs `ri` once.
pub fn run(invocation: &Invocation, input: &mut dyn PipedInput) -> Outcome {
    let options: Options = match parse_args(invocation.args.as_slice()) {
        Ok(options) => options,
        Err(message) => return failure(format!("{message}\nTry 'ri --help'.").as_str()),
    };
    if options.help {
        return Outcome { stdout: help_text(), stderr: String::new(), exit_code: 0 };
    }
    if options.version {
        return Outcome { stdout: format!("{VERSION}\n"), stderr: String::new(), exit_code: 0 };
    }

    let model: String = options.model.clone().unwrap_or_else(|| String::from(DEFAULT_MODEL));
    let tool_context: ToolContext = tool_context(invocation, model.as_str());

    if let Some((name, json)) = &options.tool {
        return run_single_tool(&tool_context, name.as_str(), json.as_str());
    }

    let prompt: String = match build_prompt(invocation, &options, input) {
        Ok(prompt) => prompt,
        Err(message) => return failure(message.as_str()),
    };
    let auth: Auth = match choose_auth(&options, invocation.vars.as_slice()) {
        Ok(auth) => auth,
        Err(message) => return failure(message.as_str()),
    };
    let base_text: String = match &options.base_url {
        Some(url) => url.clone(),
        None => String::from(variable(invocation.vars.as_slice(), "ANTHROPIC_BASE_URL").unwrap_or(DEFAULT_BASE_URL)),
    };
    let base_url: Url = match Url::parse(base_text.as_str()) {
        Ok(url) => url,
        Err(error) => return failure(format!("the base URL is not valid: {error}").as_str()),
    };

    let tools: Vec<ToolSpec> = if options.no_tools { Vec::new() } else { builtin_tools() };
    let system_prompt: String = system_prompt(invocation, &options, tools.as_slice(), model.as_str());

    let mut request: RequestConfig = RequestConfig::new(model.as_str(), system_prompt.as_str());
    request.max_tokens = options.max_tokens.unwrap_or(DEFAULT_MAX_TOKENS);
    request.thinking = request_thinking(options.thinking.as_ref());
    let config: AgentConfig = AgentConfig { request, tools, retry: RetrySettings::default() };

    let mut client: HttpModelClient = HttpModelClient::new(&base_url, auth, VERSION);
    let mut local_tools: LocalTools = LocalTools::new(tool_context);
    let mut sleeper: ThreadSleeper = ThreadSleeper;
    let mut observer: NoObserver = NoObserver;
    let result: RunResult =
        run_agent(&config, prompt.as_str(), &mut client, &mut local_tools, &mut sleeper, &mut observer);

    let output: PrintOutput = print_output(result.messages.as_slice());
    Outcome { stdout: output.stdout, stderr: output.stderr, exit_code: output.exit_code }
}

/// The context every tool call runs in. Children of `bash` can see which harness and model run them.
fn tool_context(invocation: &Invocation, model: &str) -> ToolContext {
    let mut env: Vec<(String, String)> = Vec::with_capacity(invocation.vars.len() + 4);
    let ours: [(&str, &str); 4] =
        [("AI_AGENT", "ri"), ("RI_CODING_AGENT", "true"), ("RI_PROVIDER", PROVIDER), ("RI_MODEL", model)];
    for (key, value) in &invocation.vars {
        let replaced: bool = ours.iter().any(|entry: &(&str, &str)| entry.0 == key.as_str());
        if !replaced {
            env.push((key.clone(), value.clone()));
        }
    }
    for (key, value) in &ours {
        env.push((String::from(*key), String::from(*value)));
    }
    ToolContext { cwd: invocation.cwd.clone(), env, home: invocation.home.clone() }
}

/// `--tool NAME JSON`: one tool call, validated like a model's, with no model involved.
fn run_single_tool(context: &ToolContext, name: &str, json: &str) -> Outcome {
    let mut arguments: Json = match ri_json::parse_str(json) {
        Ok(value) => value,
        Err(error) => return failure(format!("the tool arguments are not valid JSON: {error}").as_str()),
    };
    let specs: Vec<ToolSpec> = builtin_tools();
    let prepared: Json = match prepare_tool_call(specs.as_slice(), name, &mut arguments, None) {
        Ok(prepared) => prepared,
        Err(message) => return Outcome { stdout: String::new(), stderr: format!("{message}\n"), exit_code: 1 },
    };
    let outcome: ri_tools::ToolOutcome = ri_tools::run_tool(context, name, &prepared);
    let mut text: String = outcome.text;
    if !text.ends_with('\n') {
        text.push('\n');
    }
    if outcome.is_error {
        Outcome { stdout: String::new(), stderr: text, exit_code: 1 }
    } else {
        Outcome { stdout: text, stderr: String::new(), exit_code: 0 }
    }
}

/// The prompt, as Pi builds it: piped input, then each `@file`, then the message, with nothing in
/// between.
fn build_prompt(invocation: &Invocation, options: &Options, input: &mut dyn PipedInput) -> Result<String, String> {
    if options.messages.len() > 1 {
        return Err(String::from(
            "ri takes one message for now. Put the whole prompt in quotes, for example: ri \"fix the failing test\"",
        ));
    }
    let mut prompt: String = String::new();
    if let Some(text) = PipedInput::ri_cli_piped_text(input) {
        prompt.push_str(text.trim());
    }
    for file in &options.file_args {
        let path: PathBuf = resolve(invocation.cwd.as_path(), file.as_str());
        let bytes: Vec<u8> = fs::read(&path).map_err(|error: std::io::Error| format!("cannot read @{file}: {error}"))?;
        let content: String = String::from_utf8_lossy(bytes.as_slice()).into_owned();
        prompt.push_str(format!("<file name=\"{}\">\n{content}\n</file>\n", path.to_string_lossy()).as_str());
    }
    if let Some(message) = options.messages.first() {
        prompt.push_str(message.as_str());
    }
    if prompt.is_empty() {
        return Err(String::from("no prompt. Give a message, an @file, or pipe text in. Try 'ri --help'."));
    }
    Ok(prompt)
}

fn resolve(cwd: &Path, path: &str) -> PathBuf {
    let given: &Path = Path::new(path);
    if given.is_absolute() { given.to_path_buf() } else { cwd.join(given) }
}

fn choose_auth(options: &Options, vars: &[(String, String)]) -> Result<Auth, String> {
    if let Some(key) = &options.api_key {
        return Ok(Auth::ApiKey(key.clone()));
    }
    if let Some(key) = variable(vars, "ANTHROPIC_API_KEY") {
        return Ok(Auth::ApiKey(String::from(key)));
    }
    if let Some(token) = variable(vars, "ANTHROPIC_AUTH_TOKEN") {
        return Ok(Auth::Bearer(String::from(token)));
    }
    Err(String::from(
        "no credentials. Set ANTHROPIC_API_KEY (or ANTHROPIC_AUTH_TOKEN for a bearer token), or pass --api-key.",
    ))
}

fn request_thinking(thinking: Option<&Thinking>) -> RequestThinking {
    match thinking {
        Some(Thinking::Off) => RequestThinking::Disabled,
        Some(Thinking::Level(level)) => RequestThinking::Adaptive { effort: Some(effort(level.as_str())) },
        // Pi's default thinking level is medium.
        None => RequestThinking::Adaptive { effort: Some(Effort::Medium) },
    }
}

fn effort(level: &str) -> Effort {
    match level {
        "low" => Effort::Low,
        "high" => Effort::High,
        "xhigh" => Effort::XHigh,
        "max" => Effort::Max,
        _ => Effort::Medium,
    }
}

fn system_prompt(invocation: &Invocation, options: &Options, tools: &[ToolSpec], model: &str) -> String {
    let mut context_files: Vec<PromptContextFile> = Vec::new();
    if !options.no_context_files {
        let agent_dir: Option<PathBuf> = invocation.home.as_ref().map(|home: &PathBuf| home.join(".ri").join("agent"));
        for file in load_context_files(invocation.cwd.as_path(), agent_dir.as_deref()) {
            context_files.push(PromptContextFile { path: file.path, content: file.content });
        }
    }
    let model_info: ModelInfo =
        ModelInfo { id: String::from(model), name: String::from(model), provider: String::from(PROVIDER) };
    let cwd: String = invocation.cwd.to_string_lossy().into_owned();
    let input: PromptInput<'_> = PromptInput {
        tools,
        custom_prompt: options.system_prompt.as_deref(),
        append_prompt: options.append_system_prompt.as_deref(),
        context_files: context_files.as_slice(),
        model: Some(&model_info),
        cwd: cwd.as_str(),
    };
    build_system_prompt(&input)
}
