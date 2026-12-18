//! The request and result types of `run`, shared by the Linux implementation and the stub.

use std::time::Duration;

/// What the child reads on its standard input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stdin {
    /// `/dev/null`: the child sees end of file at once.
    Null,
    /// These bytes, written through a pipe while output is read; then end of file.
    Bytes(Vec<u8>),
}

/// Which output pipe a chunk came from. With `merge_stderr` everything arrives as `Stdout`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stream {
    Stdout,
    Stderr,
}

/// One child process to run.
#[derive(Debug, Clone)]
pub struct Spawn {
    /// Looked up on the PATH of *this* process (`posix_spawnp`), not on `env`'s PATH. A name with a
    /// `/` is used as a path.
    pub program: String,
    /// `argv[1..]`. `argv[0]` is `program`.
    pub args: Vec<String>,
    /// The complete environment of the child. Nothing is inherited: start from `std::env::vars()`.
    pub env: Vec<(String, String)>,
    pub stdin: Stdin,
    /// True: stderr is the same pipe as stdout, so the two arrive interleaved in write order.
    pub merge_stderr: bool,
    /// Measured on the monotonic clock from just after the spawn. On expiry the child (or its whole
    /// process group) gets SIGKILL.
    pub timeout: Option<Duration>,
    /// True: the child leads a new process group, and kills go to the whole group.
    pub own_process_group: bool,
}

impl Spawn {
    /// A request with no arguments, an empty environment, stdin from /dev/null, separate stderr,
    /// no timeout and no process group of its own.
    pub fn new(program: &str) -> Spawn {
        Spawn {
            program: program.to_string(),
            args: Vec::new(),
            env: Vec::new(),
            stdin: Stdin::Null,
            merge_stderr: false,
            timeout: None,
            own_process_group: false,
        }
    }
}

/// How the child ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exit {
    /// The exit status, if the child exited normally.
    pub code: Option<i32>,
    /// The signal number, if the child was killed by a signal (ours or anyone's).
    pub signal: Option<i32>,
    /// The timeout expired and the child (group) was killed.
    pub timed_out: bool,
    /// `OutputSink` asked to stop and the child (group) was killed.
    pub aborted: bool,
    /// When the direct child had already ended on its own before any kill, how long after the spawn
    /// that was noticed (to within about 50 ms). Pi reports this when a shell exits but background
    /// processes keep the output pipe open until the timeout.
    pub child_exited_after: Option<Duration>,
    /// From the spawn to the return of `run`.
    pub elapsed: Duration,
}

/// Exit code in the shell's convention: the exit status, or 128 + signal number. `None` only when
/// the status was lost (someone else reaped the child, e.g. SIGCHLD is ignored); Pi then reports
/// "Command terminated without an exit code".
pub fn shell_exit_code(exit: &Exit) -> Option<i32> {
    if let Some(code) = exit.code {
        return Some(code);
    }
    exit.signal.map(|signal: i32| 128 + signal)
}

/// Receives the child's output. A trait rather than `&mut dyn FnMut(Stream, &[u8]) -> bool`: that
/// closure type is higher-ranked over the slice lifetime (dialect guide 3.5 asks for none), callers
/// would have to annotate the slice parameter (3.1, rule 7), and a trait can also carry the abort
/// poll. The method names are distinctive so that no library method shadows them (3.1, rule 6).
pub trait OutputSink {
    /// Called with each chunk as it arrives. Return false to kill the child (group) and return.
    fn ri_os_output(&mut self, stream: Stream, bytes: &[u8]) -> bool;

    /// Polled about every 50 ms while waiting. Return false to abort (e.g. on Ctrl-C).
    fn ri_os_keep_running(&mut self) -> bool {
        true
    }
}

/// An `OutputSink` that keeps the first `cap` bytes of each stream and counts the rest.
#[derive(Debug, Clone)]
pub struct Capture {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub stdout_total: u64,
    pub stderr_total: u64,
    pub cap: usize,
}

impl Capture {
    pub fn new(cap: usize) -> Capture {
        Capture { stdout: Vec::new(), stderr: Vec::new(), stdout_total: 0, stderr_total: 0, cap }
    }
}

impl OutputSink for Capture {
    fn ri_os_output(&mut self, stream: Stream, bytes: &[u8]) -> bool {
        let count = bytes.len() as u64;
        match stream {
            Stream::Stdout => {
                self.stdout_total = self.stdout_total.saturating_add(count);
                keep_prefix(&mut self.stdout, self.cap, bytes);
            }
            Stream::Stderr => {
                self.stderr_total = self.stderr_total.saturating_add(count);
                keep_prefix(&mut self.stderr, self.cap, bytes);
            }
        }
        true
    }
}

fn keep_prefix(kept: &mut Vec<u8>, cap: usize, bytes: &[u8]) {
    let room = cap.saturating_sub(kept.len());
    let take = if bytes.len() < room { bytes.len() } else { room };
    if let Some(part) = bytes.get(..take) {
        kept.extend_from_slice(part);
    }
}
