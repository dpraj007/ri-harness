//! Operating-system access for Ri. The only crate that contains unsafe code or calls C.
//!
//! Written in the subset of Rust that both rustc and Rattle's Rust dialect accept.
//! The rules are in docs/research/rattle-dialect-guide.md, section 7.
//!
//! Child processes go through libc's `posix_spawnp` (Rattle has no `std::process::Command`). That
//! part exists only on Linux; elsewhere `run` and `create_private_temp_file` return
//! `OsError::Unsupported`, so that the rest of Ri still builds on any host.

pub mod checks;

mod cstr;
mod error;
mod process;
mod shell;
mod tempfile;
mod time;
mod types;

#[cfg(target_os = "linux")]
mod ffi;
#[cfg(target_os = "linux")]
mod pump;
#[cfg(target_os = "linux")]
mod spawn;
#[cfg(target_os = "linux")]
mod sys;

pub use error::OsError;
pub use process::run;
pub use shell::{inherited_env, shell_command, shell_program};
pub use tempfile::{TempFile, create_private_temp_file, temp_dir};
pub use time::now_unix_millis;
pub use types::{Capture, Exit, OutputSink, Spawn, Stdin, Stream, shell_exit_code};

#[cfg(test)]
mod tests {
    use crate::checks;

    /// Runs every check of this crate. The same checks run in the Rattle build through `ri_selftest`.
    #[test]
    fn checks_pass() {
        let mut failures: Vec<String> = Vec::new();
        for name in checks::NAMES {
            match checks::run(name) {
                Some(Ok(())) => println!("ri_os check {name}: ok"),
                Some(Err(message)) => failures.push(format!("{name}: {message}")),
                None => failures.push(format!("{name}: listed in NAMES but not handled by run()")),
            }
        }
        assert!(failures.is_empty(), "{} check(s) failed:\n{}", failures.len(), failures.join("\n"));
    }
}
