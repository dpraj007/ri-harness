//! Finds the project instruction files (`AGENTS.md`, `CLAUDE.md`) that go into the system prompt.
//!
//! This follows Pi's `loadProjectContextFiles`: the global agent directory first, then every
//! directory from the file-system root down to the working directory, one file per directory, each
//! real file only once. Pi (MIT, Earendil Inc.) is the source of the behaviour.
//!
//! Not ported: Pi's special case for a git worktree nested inside its main repository.

use std::fs;
use std::path::Path;
use std::path::PathBuf;

/// One instruction file: the path it was found at and its text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContextFile {
    pub path: String,
    pub content: String,
}

/// File names looked for in each directory, in order. The first one that is a file wins.
const CANDIDATES: &[&str] = &["AGENTS.override.md", "AGENTS.md", "AGENTS.MD", "CLAUDE.md", "CLAUDE.MD"];

const BOM: char = '\u{feff}';

/// Loads the first candidate file in `dir`, if there is one that can be read.
fn load_from_dir(dir: &Path) -> Option<ContextFile> {
    for name in CANDIDATES {
        let path: PathBuf = dir.join(name);
        let is_file: bool = match fs::metadata(&path) {
            Ok(metadata) => metadata.is_file(),
            Err(_) => false,
        };
        if !is_file {
            continue;
        }
        let Ok(bytes) = fs::read(&path) else {
            continue;
        };
        let text: String = String::from_utf8_lossy(bytes.as_slice()).into_owned();
        let content: String = match text.strip_prefix(BOM) {
            Some(rest) => String::from(rest),
            None => text,
        };
        return Some(ContextFile { path: path.to_string_lossy().into_owned(), content });
    }
    None
}

/// The key that says two paths are the same file: the real path when it can be found.
fn path_key(path: &str) -> String {
    match fs::canonicalize(path) {
        Ok(real) => real.to_string_lossy().into_owned(),
        Err(_) => String::from(path),
    }
}

/// Lists the instruction files for a run in `cwd`. `agent_dir` is the global configuration
/// directory (for Ri, `~/.ri/agent`), if there is one.
pub fn load_context_files(cwd: &Path, agent_dir: Option<&Path>) -> Vec<ContextFile> {
    let mut files: Vec<ContextFile> = Vec::new();
    let mut seen: Vec<String> = Vec::new();

    if let Some(dir) = agent_dir
        && let Some(file) = load_from_dir(dir)
    {
        seen.push(path_key(file.path.as_str()));
        files.push(file);
    }

    // Walk from the working directory up to the root, then reverse, so the nearest file comes last.
    let mut ancestors: Vec<ContextFile> = Vec::new();
    let mut current: Option<&Path> = Some(cwd);
    while let Some(dir) = current {
        if let Some(file) = load_from_dir(dir) {
            let key: String = path_key(file.path.as_str());
            if !seen.contains(&key) {
                seen.push(key);
                ancestors.push(file);
            }
        }
        current = dir.parent();
    }
    ancestors.reverse();
    files.extend(ancestors);
    files
}
