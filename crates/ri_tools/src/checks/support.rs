//! Helpers shared by the checks: private temp directories, contexts and comparisons.

use std::path::{Path, PathBuf};

use ri_json::Json;

use crate::{ToolContext, ToolOutcome, run_tool};

/// A directory under the system temp dir, unique to one check run. Removed by `with_temp_dir`.
pub(crate) struct TempDir {
    pub path: PathBuf,
}

impl TempDir {
    /// The directory as text (all paths in the checks are UTF-8).
    pub fn text(&self) -> String {
        self.path.to_str().map(|p: &str| p.to_string()).unwrap_or_default()
    }

    /// `<dir>/<relative>` as text.
    pub fn join(&self, relative: &str) -> String {
        format!("{}/{relative}", self.text().trim_end_matches('/'))
    }

    /// A context whose cwd is this directory, with the inherited environment and `home` as given.
    pub fn context(&self) -> ToolContext {
        ToolContext { cwd: self.path.clone(), env: ri_os::inherited_env(), home: Some(PathBuf::from(self.join("home"))) }
    }
}

/// Creates a fresh directory named after `check`, runs `body` in it, and removes it afterwards
/// whatever `body` returned.
pub(crate) fn with_temp_dir(check: &str, body: impl FnOnce(&TempDir) -> Result<(), String>) -> Result<(), String> {
    let dir = create_temp_dir(check)?;
    let result = body(&dir);
    let removed = std::fs::remove_dir_all(dir.path.as_path());
    match (result, removed) {
        (Err(message), _) => Err(message),
        (Ok(()), Err(error)) => Err(format!("could not remove {}: {error}", dir.text())),
        (Ok(()), Ok(())) => Ok(()),
    }
}

fn create_temp_dir(check: &str) -> Result<TempDir, String> {
    // canonicalize: the tools print resolved paths, and /tmp may be a link (macOS-like setups).
    let base = std::fs::canonicalize(ri_os::temp_dir()).unwrap_or_else(|_| ri_os::temp_dir());
    let stamp = ri_os::now_unix_millis();
    for attempt in 0..1000u32 {
        let path = base.join(format!("ri-tools-check-{check}-{stamp}-{attempt}"));
        match std::fs::create_dir(path.as_path()) {
            Ok(()) => return Ok(TempDir { path }),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(format!("could not create {}: {error}", path.display())),
        }
    }
    Err("could not find a free temp directory name".to_string())
}

/// Parses a JSON literal used as tool arguments.
pub(crate) fn json(text: &str) -> Result<Json, String> {
    ri_json::parse_str(text).map_err(|e: ri_json::JsonError| format!("bad JSON in check {text}: {e}"))
}

/// Arguments `{"path": path, ...}` built with ri_json, so paths need no escaping by hand.
pub(crate) fn object(members: &[(&str, Json)]) -> Json {
    let mut out = Json::object();
    for member in members {
        out.set(member.0, member.1.clone());
    }
    out
}

/// Runs `tool` in `context` with `arguments` (JSON text).
pub(crate) fn call(context: &ToolContext, tool: &str, arguments: &str) -> Result<ToolOutcome, String> {
    Ok(run_tool(context, tool, &json(arguments)?))
}

/// Expects exactly `text` and `is_error`.
pub(crate) fn expect_outcome(what: &str, outcome: &ToolOutcome, text: &str, is_error: bool) -> Result<(), String> {
    if outcome.text == text && outcome.is_error == is_error {
        return Ok(());
    }
    Err(format!(
        "{what}: expected is_error={is_error} text {text:?}, got is_error={} text {:?}",
        outcome.is_error, outcome.text
    ))
}

/// Expects an outcome with the error flag `is_error` whose text contains `part`.
pub(crate) fn expect_contains(what: &str, outcome: &ToolOutcome, part: &str, is_error: bool) -> Result<(), String> {
    if outcome.text.contains(part) && outcome.is_error == is_error {
        return Ok(());
    }
    Err(format!(
        "{what}: expected is_error={is_error} and text containing {part:?}, got is_error={} text {:?}",
        outcome.is_error,
        short(outcome.text.as_str())
    ))
}

/// Expects the file at `path` to hold exactly `content`.
pub(crate) fn expect_file(path: &str, content: &[u8]) -> Result<(), String> {
    match std::fs::read(path) {
        Ok(bytes) if bytes.as_slice() == content => Ok(()),
        Ok(bytes) => Err(format!(
            "{path}: expected {:?}, got {:?}",
            short(String::from_utf8_lossy(content).as_ref()),
            short(String::from_utf8_lossy(bytes.as_slice()).as_ref())
        )),
        Err(error) => Err(format!("{path}: could not read: {error}")),
    }
}

/// Writes a file for a check.
pub(crate) fn put(path: &str, content: &[u8]) -> Result<(), String> {
    std::fs::write(path, content).map_err(|e: std::io::Error| format!("could not write {path}: {e}"))
}

/// Creates a directory for a check.
pub(crate) fn make_dir(path: &str) -> Result<(), String> {
    std::fs::create_dir_all(path).map_err(|e: std::io::Error| format!("could not create {path}: {e}"))
}

/// At most 300 bytes of `text` for an error message.
pub(crate) fn short(text: &str) -> String {
    if text.len() <= 300 {
        return text.to_string();
    }
    let mut end = 300;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}... ({} bytes)", text.get(..end).unwrap_or(""), text.len())
}

/// Whether `path` exists (without following a final link).
pub(crate) fn exists(path: &str) -> bool {
    std::fs::symlink_metadata(Path::new(path)).is_ok()
}

/// The path after `Full output: ` in a bash notice, if any.
pub(crate) fn full_output_path(text: &str) -> Option<String> {
    let start = text.find("Full output: ")? + "Full output: ".len();
    let rest = text.get(start..)?;
    let end = rest.find(']')?;
    rest.get(..end).map(|p: &str| p.to_string())
}

/// Removes a bash spill file named in `text` (checks must leave nothing behind).
pub(crate) fn remove_full_output(text: &str) {
    if let Some(path) = full_output_path(text) {
        let _ = std::fs::remove_file(path.as_str());
    }
}

/// Runs `command` with the shell for a check's own set-up (links, permissions). Linux only.
pub(crate) fn sh(command: &str) -> Result<String, String> {
    let spawn = ri_os::shell_command(command, ri_os::inherited_env(), None);
    let mut capture = ri_os::Capture::new(1 << 20);
    match ri_os::run(&spawn, &mut capture) {
        Ok(exit) if exit.code == Some(0) => Ok(String::from_utf8_lossy(capture.stdout.as_slice()).into_owned()),
        Ok(_) => Err(format!("set-up command failed: {command}: {}", String::from_utf8_lossy(capture.stdout.as_slice()))),
        Err(error) => Err(format!("set-up command could not run: {command}: {error}")),
    }
}

/// `text` quoted for the shell.
pub(crate) fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

/// Whether this process may write a file whose mode forbids it (root, or CAP_DAC_OVERRIDE): then
/// Node's `access` succeeds too, so a permission check expects success.
pub(crate) fn bypasses_permissions(dir: &TempDir) -> Result<bool, String> {
    let probe = dir.join("permission-probe");
    put(probe.as_str(), b"x")?;
    sh(format!("chmod 444 {}", quote(probe.as_str())).as_str())?;
    let writable = std::fs::OpenOptions::new().write(true).open(probe.as_str()).is_ok();
    let _ = std::fs::remove_file(probe.as_str());
    Ok(writable)
}
