//! Helpers for the bash tool: which shell to use, the inherited environment, and the `Spawn` that
//! Pi's bash tool amounts to. std only, so they build on every platform.

use std::path::Path;
use std::time::Duration;

use crate::types::{Spawn, Stdin};

/// Pi's choice of shell: `/bin/bash`, else `bash` found on PATH, else `sh`.
pub fn shell_program() -> String {
    if Path::new("/bin/bash").is_file() {
        return "/bin/bash".to_string();
    }
    let path = std::env::var_os("PATH").map(|value: std::ffi::OsString| String::from_utf8(value.into_encoded_bytes()));
    if let Some(Ok(path)) = path {
        for dir in path.split(':') {
            if !dir.is_empty() && Path::new(dir).join("bash").is_file() {
                return "bash".to_string();
            }
        }
    }
    "sh".to_string()
}

/// This process's environment, in the order the OS gives it. Entries that are not UTF-8 are left
/// out rather than panicking (`std::env::vars` panics on them, dialect guide 2.4).
pub fn inherited_env() -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for (key, value) in std::env::vars_os() {
        let key = String::from_utf8(key.into_encoded_bytes());
        let value = String::from_utf8(value.into_encoded_bytes());
        if let (Ok(key), Ok(value)) = (key, value) {
            out.push((key, value));
        }
    }
    out
}

/// `<shell> -c <command>` as Pi's bash tool runs it: stdin from /dev/null, stderr merged into
/// stdout in arrival order, its own process group (so a kill reaches every descendant).
pub fn shell_command(command: &str, env: Vec<(String, String)>, timeout: Option<Duration>) -> Spawn {
    Spawn {
        program: shell_program(),
        args: vec!["-c".to_string(), command.to_string()],
        env,
        stdin: Stdin::Null,
        merge_stderr: true,
        timeout,
        own_process_group: true,
    }
}
