//! Checks for context-file discovery.

use std::fs;
use std::path::Path;
use std::path::PathBuf;

use crate::checks::support::expect;
use crate::checks::support::expect_eq;
use crate::checks::support::fresh_dir;
use crate::checks::support::remove_dir;
use crate::checks::support::write_file;
use crate::context_files::ContextFile;
use crate::context_files::load_context_files;

/// The files found inside `root`, as (path relative to root with "/" separators, content).
fn found_in(root: &Path, files: &[ContextFile]) -> Vec<(String, String)> {
    let prefix: String = root.to_string_lossy().into_owned();
    let mut found: Vec<(String, String)> = Vec::new();
    for file in files {
        if let Some(rest) = file.path.strip_prefix(prefix.as_str()) {
            let relative: String = rest.replace('\\', "/").trim_start_matches('/').to_string();
            found.push((relative, file.content.clone()));
        }
    }
    found
}

fn expect_found(found: &[(String, String)], expected: &[(&str, &str)]) -> Result<(), String> {
    if found.len() != expected.len() {
        return Err(format!("expected {} file(s) {expected:?}, got {found:?}", expected.len()));
    }
    for (index, (path, content)) in expected.iter().enumerate() {
        expect_eq("path", found[index].0.as_str(), path)?;
        expect_eq("content", found[index].1.as_str(), content)?;
    }
    Ok(())
}

pub fn check_order_and_candidates() -> Result<(), String> {
    let root: PathBuf = fresh_dir("context-order")?;
    let result: Result<(), String> = (|| {
        // The override wins over AGENTS.md in the same directory; CLAUDE.md is used when alone.
        write_file(&root.join("AGENTS.md"), "root agents")?;
        write_file(&root.join("project/AGENTS.override.md"), "override")?;
        write_file(&root.join("project/AGENTS.md"), "shadowed")?;
        write_file(&root.join("project/sub/CLAUDE.md"), "claude")?;
        fs::create_dir_all(root.join("project/sub/deep")).map_err(|error: std::io::Error| error.to_string())?;

        let files: Vec<ContextFile> = load_context_files(&root.join("project/sub/deep"), None);
        expect_found(
            found_in(&root, files.as_slice()).as_slice(),
            &[("AGENTS.md", "root agents"), ("project/AGENTS.override.md", "override"), ("project/sub/CLAUDE.md", "claude")],
        )
    })();
    remove_dir(&root);
    result
}

pub fn check_global_first_and_deduplicated() -> Result<(), String> {
    let root: PathBuf = fresh_dir("context-global")?;
    let result: Result<(), String> = (|| {
        write_file(&root.join("home/agent/AGENTS.md"), "global")?;
        write_file(&root.join("work/AGENTS.md"), "work")?;
        let files: Vec<ContextFile> = load_context_files(&root.join("work"), Some(root.join("home/agent").as_path()));
        expect_found(
            found_in(&root, files.as_slice()).as_slice(),
            &[("home/agent/AGENTS.md", "global"), ("work/AGENTS.md", "work")],
        )?;

        // When the working directory is the global directory, its file is listed once.
        let files: Vec<ContextFile> = load_context_files(&root.join("home/agent"), Some(root.join("home/agent").as_path()));
        expect_found(found_in(&root, files.as_slice()).as_slice(), &[("home/agent/AGENTS.md", "global")])?;

        // A global directory that does not exist is not an error.
        let files: Vec<ContextFile> = load_context_files(&root.join("work"), Some(root.join("missing").as_path()));
        expect_found(found_in(&root, files.as_slice()).as_slice(), &[("work/AGENTS.md", "work")])
    })();
    remove_dir(&root);
    result
}

pub fn check_strip_bom_and_skip_directories() -> Result<(), String> {
    let root: PathBuf = fresh_dir("context-bom")?;
    let result: Result<(), String> = (|| {
        write_file(&root.join("a/AGENTS.md"), "\u{feff}with bom")?;
        // A directory named like a candidate is skipped, and the next candidate is used.
        fs::create_dir_all(root.join("b/AGENTS.md")).map_err(|error: std::io::Error| error.to_string())?;
        write_file(&root.join("b/CLAUDE.md"), "fallback")?;

        let files: Vec<ContextFile> = load_context_files(&root.join("a"), None);
        expect_found(found_in(&root, files.as_slice()).as_slice(), &[("a/AGENTS.md", "with bom")])?;
        let files: Vec<ContextFile> = load_context_files(&root.join("b"), None);
        expect_found(found_in(&root, files.as_slice()).as_slice(), &[("b/CLAUDE.md", "fallback")])?;

        let files: Vec<ContextFile> = load_context_files(&root.join("does/not/exist"), None);
        expect("a missing working directory finds nothing under it", found_in(&root, files.as_slice()).is_empty())
    })();
    remove_dir(&root);
    result
}
