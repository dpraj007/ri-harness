//! The `curl` transport for `https://` URLs.
//!
//! curl is run with `--raw -i`, so its standard output is the response exactly as it came off the
//! wire after TLS: status line, headers and the still-chunked body. The request's headers, which
//! include the API key, are passed on curl's standard input as a config file, so they never appear
//! in the process list. The body goes through a private temporary file.

use std::fs;
use std::io::Write;

use ri_os::Exit;
use ri_os::OsError;
use ri_os::OutputSink;
use ri_os::Spawn;
use ri_os::Stdin;
use ri_os::Stream;
use ri_os::TempFile;

use crate::transport::ByteSink;
use crate::transport::Request;

const STDERR_LIMIT: usize = 4096;
const CONNECT_TIMEOUT_SECONDS: u32 = 30;

/// Writes `text` as a double-quoted curl config value.
fn push_quoted(out: &mut String, text: &str) {
    out.push('"');
    for character in text.chars() {
        match character {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\t' => out.push_str("\\t"),
            _ => out.push(character),
        }
    }
    out.push('"');
}

fn has_line_break_or_control(text: &str) -> bool {
    text.chars().any(|character: char| character != '\t' && character.is_control())
}

/// Builds the config file that tells curl what to send. `body_path` is the file holding the body.
pub fn build_config(request: &Request<'_>, url_text: &str, body_path: &str) -> Result<String, String> {
    let mut config: String = String::new();

    if has_line_break_or_control(url_text) || has_line_break_or_control(body_path) {
        return Err(String::from("the URL or the temporary file path contains a control character"));
    }
    config.push_str("url = ");
    push_quoted(&mut config, url_text);
    config.push('\n');
    config.push_str("request = ");
    push_quoted(&mut config, request.method);
    config.push('\n');

    for (name, value) in request.headers {
        if has_line_break_or_control(name.as_str()) || has_line_break_or_control(value.as_str()) || name.contains(':') {
            return Err(format!("the request header \"{name}\" is not valid"));
        }
        config.push_str("header = ");
        push_quoted(&mut config, format!("{name}: {value}").as_str());
        config.push('\n');
    }
    // curl would otherwise add "Expect: 100-continue" to a large body, and the interim response
    // would arrive ahead of the real one.
    config.push_str("header = \"Expect:\"\n");

    config.push_str("data-binary = ");
    push_quoted(&mut config, format!("@{body_path}").as_str());
    config.push('\n');
    config.push_str(format!("connect-timeout = {CONNECT_TIMEOUT_SECONDS}\n").as_str());
    Ok(config)
}

/// The options given on the command line. Nothing secret is here.
pub fn arguments() -> Vec<String> {
    let options: [&str; 9] = [
        "--silent",
        "--show-error",
        "--no-buffer",
        "--http1.1",
        "--raw",
        "--include",
        "--suppress-connect-headers",
        "--config",
        "-",
    ];
    options.iter().map(|option: &&str| String::from(*option)).collect()
}

/// Passes curl's standard output to the response sink and keeps the start of its standard error.
struct Relay<'a> {
    sink: &'a mut dyn ByteSink,
    stderr: Vec<u8>,
    received: bool,
    finished: bool,
}

impl OutputSink for Relay<'_> {
    fn ri_os_output(&mut self, stream: Stream, bytes: &[u8]) -> bool {
        match stream {
            Stream::Stdout => {
                self.received = true;
                if !ByteSink::ri_cli_push_bytes(self.sink, bytes) {
                    self.finished = true;
                    return false;
                }
                true
            }
            Stream::Stderr => {
                let room: usize = STDERR_LIMIT.saturating_sub(self.stderr.len());
                let take: usize = if bytes.len() < room { bytes.len() } else { room };
                if let Some(part) = bytes.get(..take) {
                    self.stderr.extend_from_slice(part);
                }
                true
            }
        }
    }
}

fn full_url(request: &Request<'_>) -> String {
    let url = request.url;
    format!("{}://{}{}", url.scheme.as_str(), url.host_header(), url.path)
}

pub fn send(request: &Request<'_>, sink: &mut dyn ByteSink) -> Result<(), String> {
    let mut body_file: TempFile = ri_os::create_private_temp_file("ri-request-", ".json")
        .map_err(|error: OsError| format!("could not create a temporary file for the request: {error}"))?;
    let body_path: String = body_file.path.to_string_lossy().into_owned();

    let outcome: Result<(), String> = match body_file.file.write_all(request.body).and_then(|_| body_file.file.flush()) {
        Ok(()) => run_curl(request, body_path.as_str(), sink),
        Err(error) => Err(format!("could not write the request to a temporary file: {error}")),
    };

    // A panic or a kill would skip this; the file is private and holds only the request body.
    let _ = fs::remove_file(&body_file.path);
    outcome
}

fn run_curl(request: &Request<'_>, body_path: &str, sink: &mut dyn ByteSink) -> Result<(), String> {
    let config: String = build_config(request, full_url(request).as_str(), body_path)?;

    let mut spawn: Spawn = Spawn::new("curl");
    spawn.args = arguments();
    spawn.env = ri_os::inherited_env();
    spawn.stdin = Stdin::Bytes(config.into_bytes());
    spawn.merge_stderr = false;
    spawn.timeout = None;
    spawn.own_process_group = false;

    let mut relay: Relay<'_> = Relay { sink, stderr: Vec::new(), received: false, finished: false };
    let exit: Exit = match ri_os::run(&spawn, &mut relay) {
        Ok(exit) => exit,
        Err(error) if error.is_not_found() => {
            return Err(String::from(
                "https:// URLs need the curl program, and it was not found on PATH. Install curl, or use an http:// base URL.",
            ));
        }
        Err(error) => return Err(format!("could not run curl: {error}")),
    };

    // Once the sink has the whole response, curl is stopped on purpose, so its status means nothing.
    if relay.finished || exit.code == Some(0) {
        return Ok(());
    }
    let detail: String = String::from_utf8_lossy(relay.stderr.as_slice()).trim().to_string();
    let status: String = match exit.code {
        Some(code) => format!("exit status {code}"),
        None => String::from("no exit status"),
    };
    if relay.received {
        // Part of a response arrived; let the parser report what is missing.
        return Ok(());
    }
    if detail.is_empty() { Err(format!("curl failed ({status})")) } else { Err(format!("curl failed ({status}): {detail}")) }
}
