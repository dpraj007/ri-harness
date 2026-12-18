//! Turns a `Spawn` into the NUL-terminated strings that `posix_spawnp` needs. Runs on every platform
//! so that bad input is rejected the same way everywhere. A NUL inside a string is an error: C would
//! silently cut the string there.

use std::ffi::CString;

use crate::error::OsError;
use crate::types::Spawn;

/// The owned strings behind argv and envp. They must outlive the pointer lists built from them.
/// Off Linux they are only validated, never used.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) struct CommandStrings {
    /// The program name as given, for error messages.
    pub name: String,
    pub program: CString,
    /// argv, starting with the program name.
    pub argv: Vec<CString>,
    /// envp entries, each `KEY=VALUE`.
    pub envp: Vec<CString>,
}

/// Copies `bytes` into a `CString`, refusing interior NUL bytes. `what` names the string in the error.
pub(crate) fn c_string(what: &str, bytes: &[u8]) -> Result<CString, OsError> {
    match CString::new(bytes.to_vec()) {
        Ok(value) => Ok(value),
        Err(_) => Err(OsError::InvalidInput(format!("{what} contains a NUL byte"))),
    }
}

/// Validates and converts every string of `spawn`.
pub(crate) fn command_strings(spawn: &Spawn) -> Result<CommandStrings, OsError> {
    if spawn.program.is_empty() {
        return Err(OsError::InvalidInput("program name is empty".to_string()));
    }
    let program = c_string("program name", spawn.program.as_bytes())?;
    let mut argv: Vec<CString> = Vec::with_capacity(spawn.args.len() + 1);
    argv.push(program.clone());
    for (index, arg) in spawn.args.iter().enumerate() {
        argv.push(c_string(format!("argument {}", index + 1).as_str(), arg.as_bytes())?);
    }
    let mut envp: Vec<CString> = Vec::with_capacity(spawn.env.len());
    for (key, value) in spawn.env.iter() {
        envp.push(env_entry(key.as_str(), value.as_str())?);
    }
    Ok(CommandStrings { name: spawn.program.clone(), program, argv, envp })
}

fn env_entry(key: &str, value: &str) -> Result<CString, OsError> {
    if key.is_empty() || key.contains('=') {
        return Err(OsError::InvalidInput(format!("environment variable name \"{key}\" is empty or contains '='")));
    }
    let mut entry: Vec<u8> = Vec::with_capacity(key.len() + value.len() + 1);
    entry.extend_from_slice(key.as_bytes());
    entry.push(b'=');
    entry.extend_from_slice(value.as_bytes());
    c_string(format!("environment variable {key}").as_str(), entry.as_slice())
}
