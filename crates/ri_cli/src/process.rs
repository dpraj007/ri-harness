//! The real process around a run: reads the arguments, environment and piped input, runs, and writes
//! the result.

use std::io::IsTerminal;
use std::io::Read;
use std::io::Write;
use std::path::PathBuf;

use crate::app::Invocation;
use crate::app::Outcome;
use crate::app::PipedInput;
use crate::app::run;

/// The process's real standard input. Pi reads it whenever it is piped. A terminal is never read:
/// that would block waiting for the user.
pub struct ProcessInput;

impl PipedInput for ProcessInput {
    fn ri_cli_piped_text(&mut self) -> Option<String> {
        let mut stdin = std::io::stdin();
        if stdin.is_terminal() {
            return None;
        }
        let mut bytes: Vec<u8> = Vec::new();
        match stdin.read_to_end(&mut bytes) {
            Ok(_) => Some(String::from_utf8_lossy(bytes.as_slice()).into_owned()),
            Err(_) => None,
        }
    }
}

/// Builds the invocation from the real process.
pub fn invocation_from_process() -> Invocation {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let vars: Vec<(String, String)> = ri_os::inherited_env();
    let cwd: PathBuf = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let home: Option<PathBuf> = home_from(vars.as_slice());
    Invocation { args, vars, cwd, home }
}

fn home_from(vars: &[(String, String)]) -> Option<PathBuf> {
    for (key, value) in vars {
        if key == "HOME" && !value.is_empty() {
            return Some(PathBuf::from(value.as_str()));
        }
    }
    None
}

/// Runs `ri` for the real process and returns the exit status. Output is written and flushed here,
/// because nothing is flushed for us if the process ends abruptly.
pub fn main_entry() -> i32 {
    let invocation: Invocation = invocation_from_process();
    let mut input: ProcessInput = ProcessInput;
    let outcome: Outcome = run(&invocation, &mut input);

    let mut stdout = std::io::stdout();
    let _ = stdout.write_all(outcome.stdout.as_bytes());
    let _ = stdout.flush();
    let mut stderr = std::io::stderr();
    let _ = stderr.write_all(outcome.stderr.as_bytes());
    let _ = stderr.flush();
    outcome.exit_code
}
