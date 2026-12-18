//! The context's directories as the text the path functions work on.

use std::path::Path;

use crate::context::ToolContext;

/// A path as UTF-8 text, if it is UTF-8.
pub fn path_text(path: &Path) -> Option<String> {
    path.to_str().map(|text: &str| text.to_string())
}

/// The working directory as absolute UTF-8 text. A relative `cwd` is taken relative to the process's
/// current directory, as Node's `path.resolve` would.
pub fn cwd_text(context: &ToolContext) -> Result<String, String> {
    let Some(cwd) = path_text(context.cwd.as_path()) else {
        return Err(format!("The working directory is not valid UTF-8: {}", context.cwd.display()));
    };
    if cwd.starts_with('/') {
        return Ok(cwd);
    }
    let current = std::env::current_dir().ok().and_then(|dir: std::path::PathBuf| path_text(dir.as_path()));
    match current {
        Some(current) => crate::paths::resolve_to_cwd(cwd.as_str(), current.as_str(), None),
        None => Ok(cwd),
    }
}

/// The home directory as UTF-8 text, if there is one.
pub fn home_text(context: &ToolContext) -> Option<String> {
    context.home.as_ref().and_then(|home: &std::path::PathBuf| path_text(home.as_path()))
}

/// `Option<String>` as `Option<&str>`, without relying on `Deref` (dialect guide 3.1).
pub fn as_str(text: &Option<String>) -> Option<&str> {
    text.as_ref().map(|t: &String| t.as_str())
}
