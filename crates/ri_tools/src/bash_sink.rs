//! Where `bash` output goes while the command runs: the decoded tail (`ri_text::OutputTail`) and,
//! once the output is too long to show whole, a private temp file with all of it.
//!
//! Ported from Pi's `packages/coding-agent/src/core/tools/output-accumulator.ts` and
//! `src/utils/output-files.ts` (MIT, Copyright (c) 2026 Earendil Inc.): raw chunks are kept in memory
//! until `needs_full_output_file()` first holds (more than 50KB or 2000 lines); then the file is
//! created, everything seen so far is written to it, and every later chunk follows. The file holds
//! the raw bytes exactly as the command wrote them. If creating or writing it fails, the file is
//! dropped (and removed if it was created) and the notice reports the error instead of a path.

use std::fs::File;
use std::io::Write;

use ri_os::{OutputSink, Stream};
use ri_text::{FullOutputFile, OutputTail};

use crate::context::Interrupt;
use crate::node_errors::{self, NodeError};

/// The temp file name: `<tmpdir>/ri-bash-XXXXXX.log`.
pub const TEMP_FILE_PREFIX: &str = "ri-bash-";
pub const TEMP_FILE_SUFFIX: &str = ".log";

enum FileState {
    /// Not needed yet: the raw output so far.
    Pending(Vec<Vec<u8>>),
    Open { file: File, path: String },
    Failed(String),
}

/// Receives the command's output (an `ri_os::OutputSink`) and polls the caller's `Interrupt`.
pub struct BashSink<'a> {
    tail: OutputTail,
    file: FileState,
    interrupt: &'a mut dyn Interrupt,
}

impl<'a> BashSink<'a> {
    pub fn new(interrupt: &'a mut dyn Interrupt) -> BashSink<'a> {
        BashSink { tail: OutputTail::default(), file: FileState::Pending(Vec::new()), interrupt }
    }

    fn accept(&mut self, bytes: &[u8]) {
        // A fresh tail is only finished by `finish`, after the command.
        let _ = self.tail.push(bytes);
        let needs_file = self.tail.needs_full_output_file();
        match &mut self.file {
            FileState::Pending(chunks) => {
                if needs_file {
                    let mut earlier = std::mem::take(chunks);
                    earlier.push(bytes.to_vec());
                    self.file = open_with(earlier);
                } else if !bytes.is_empty() {
                    chunks.push(bytes.to_vec());
                }
            }
            FileState::Open { file, path } => {
                if let Err(error) = file.write_all(bytes) {
                    let message = node_errors::from_io(&error, "write", None).message;
                    let path = path.clone();
                    remove_quietly(path.as_str());
                    self.file = FileState::Failed(message);
                }
            }
            FileState::Failed(_) => {}
        }
    }

    /// Ends the output: flushes the decoder, creates the file if the output needs one, and closes it.
    /// Returns the tail and where the full output went, if anywhere.
    pub fn finish(mut self) -> (OutputTail, Option<FullOutputFile>) {
        self.tail.finish();
        if self.tail.needs_full_output_file()
            && let FileState::Pending(chunks) = &mut self.file
        {
            let earlier = std::mem::take(chunks);
            self.file = open_with(earlier);
        }
        let file = match self.file {
            FileState::Pending(_) => None,
            FileState::Failed(message) => Some(FullOutputFile::Failed(message)),
            FileState::Open { mut file, path } => match file.flush().and_then(|_| file.sync_all()) {
                Ok(()) => Some(FullOutputFile::Saved(path)),
                Err(error) => {
                    remove_quietly(path.as_str());
                    Some(FullOutputFile::Failed(node_errors::from_io(&error, "write", None).message))
                }
            },
        };
        (self.tail, file)
    }
}

/// Creates the temp file and writes `chunks` to it.
fn open_with(chunks: Vec<Vec<u8>>) -> FileState {
    let created = match ri_os::create_private_temp_file(TEMP_FILE_PREFIX, TEMP_FILE_SUFFIX) {
        Ok(created) => created,
        Err(error) => return FileState::Failed(create_error(&error).message),
    };
    let mut file = created.file;
    let path = created.path.to_str().map(|p: &str| p.to_string()).unwrap_or_default();
    for chunk in &chunks {
        if let Err(error) = file.write_all(chunk.as_slice()) {
            remove_quietly(path.as_str());
            return FileState::Failed(node_errors::from_io(&error, "write", None).message);
        }
    }
    FileState::Open { file, path }
}

/// Node's message when opening the output file fails (`open '<path>'`); the random part of the
/// name is unknown then, so it is shown as libc's template.
fn create_error(error: &ri_os::OsError) -> NodeError {
    match error {
        ri_os::OsError::Call { errno, .. } => {
            let template = format!("{}/{TEMP_FILE_PREFIX}XXXXXX{TEMP_FILE_SUFFIX}", temp_dir_text());
            node_errors::from_errno(*errno, "open", Some(template.as_str()))
        }
        other => NodeError { code: "UNKNOWN".to_string(), message: other.to_string() },
    }
}

fn temp_dir_text() -> String {
    let dir = ri_os::temp_dir();
    let text = dir.to_str().map(|p: &str| p.to_string()).unwrap_or_default();
    text.trim_end_matches('/').to_string()
}

fn remove_quietly(path: &str) {
    if !path.is_empty() {
        let _ = std::fs::remove_file(path);
    }
}

impl OutputSink for BashSink<'_> {
    fn ri_os_output(&mut self, _stream: Stream, bytes: &[u8]) -> bool {
        self.accept(bytes);
        true
    }

    fn ri_os_keep_running(&mut self) -> bool {
        !self.interrupt.ri_tools_interrupted()
    }
}
