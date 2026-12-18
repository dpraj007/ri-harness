//! What every tool call gets and returns.

use std::path::PathBuf;

/// Where a tool call runs.
#[derive(Debug, Clone)]
pub struct ToolContext {
    /// Relative paths resolve against this, and `bash` runs here. Ri never changes directory, so this is
    /// normally the process's current directory; when it is not, `bash` changes into it first (see
    /// `bash.rs`).
    pub cwd: PathBuf,
    /// The complete environment of `bash` children. The caller starts from the inherited environment
    /// (`ri_os::inherited_env`) and adds its `RI_*` entries.
    pub env: Vec<(String, String)>,
    /// The home directory used for `~` expansion. `None` leaves `~` as written.
    pub home: Option<PathBuf>,
}

/// What a tool call returns: the text the model sees, and whether it is an error result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolOutcome {
    pub text: String,
    pub is_error: bool,
}

impl ToolOutcome {
    pub fn ok(text: String) -> ToolOutcome {
        ToolOutcome { text, is_error: false }
    }

    pub fn error(text: String) -> ToolOutcome {
        ToolOutcome { text, is_error: true }
    }
}

/// Lets a caller abort a running `bash` command (for example on Ctrl-C). Polled about every 50 ms
/// while the command runs; returning true kills the command's whole process group, and the result is
/// Pi's "Command aborted" error with the output so far.
///
/// The method name is distinctive so that no library method shadows it (dialect guide 3.1, rule 6).
pub trait Interrupt {
    fn ri_tools_interrupted(&mut self) -> bool;
}

/// An `Interrupt` that never fires.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoInterrupt;

impl Interrupt for NoInterrupt {
    fn ri_tools_interrupted(&mut self) -> bool {
        false
    }
}
