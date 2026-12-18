//! The crate's error type. It keeps structured data (call name, errno) because a Rattle `io::Error`
//! keeps only its text (dialect guide 3.4, rule 12), and it never quotes OS error text, which differs
//! between libcs.

use std::fmt;

/// Everything that can go wrong in `ri_os`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OsError {
    /// A libc call failed. `errno` is the raw error number (from `__errno_location`, or the return
    /// value for the `posix_spawn*` family, which reports errors that way).
    Call { call: &'static str, errno: i32 },
    /// `posix_spawnp` could not start `program`. errno 2 (ENOENT) means it was not found on PATH.
    Spawn { program: String, errno: i32 },
    /// The request itself is invalid, e.g. a NUL byte inside an argument.
    InvalidInput(String),
    /// Process spawning only exists on Linux.
    Unsupported(&'static str),
}

impl OsError {
    /// The raw errno, when the error came from the OS.
    pub fn errno(&self) -> Option<i32> {
        match self {
            OsError::Call { errno, .. } => Some(*errno),
            OsError::Spawn { errno, .. } => Some(*errno),
            OsError::InvalidInput(_) => None,
            OsError::Unsupported(_) => None,
        }
    }

    /// True when the program to run was not found (ENOENT from `posix_spawnp`).
    pub fn is_not_found(&self) -> bool {
        matches!(self, OsError::Spawn { errno: 2, .. })
    }
}

impl fmt::Display for OsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OsError::Call { call, errno } => write!(f, "{call} failed (errno {errno})"),
            OsError::Spawn { program, errno } => {
                if *errno == 2 {
                    write!(f, "posix_spawnp could not find program \"{program}\" (errno 2)")
                } else {
                    write!(f, "posix_spawnp failed to start \"{program}\" (errno {errno})")
                }
            }
            OsError::InvalidInput(message) => write!(f, "invalid input: {message}"),
            OsError::Unsupported(what) => write!(f, "{what} is not supported on this platform (Linux only)"),
        }
    }
}
