//! The file-system calls Pi's tools make, with Node's error texts: each wrapper names the system call
//! that fails first in Node for that operation (`access`, `lstat`, `realpath`, `open`, `read`,
//! `mkdir`, `write`), so the model sees the same message. Paths are absolute and UTF-8.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};

use crate::node_errors::{self, EEXIST, ENOENT, NodeError};

/// What `access` checks besides existence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccessMode {
    /// `R_OK` (read).
    Read,
    /// `R_OK | W_OK` (edit).
    ReadWrite,
}

fn check_nul(path: &str) -> Result<(), NodeError> {
    if path.contains('\0') { Err(node_errors::nul_in_path(path)) } else { Ok(()) }
}

/// `fs.promises.access(path, mode)`. std has no `access(2)`, so it is emulated with the calls that
/// fail the same way: `stat` for a missing or unreachable path, then opening a regular file for
/// reading (and writing), or a directory for listing. Directories are not checked for write access,
/// and special files (FIFOs, devices) are not opened, so that the check can never block.
pub fn access(path: &str, mode: AccessMode) -> Result<(), NodeError> {
    check_nul(path)?;
    let error = |e: &std::io::Error| node_errors::from_io(e, "access", Some(path));
    let metadata = fs::metadata(path).map_err(|e: std::io::Error| error(&e))?;
    if metadata.is_dir() {
        fs::read_dir(path).map_err(|e: std::io::Error| error(&e))?;
        return Ok(());
    }
    if !metadata.is_file() {
        return Ok(());
    }
    let mut options = OpenOptions::new();
    options.read(true);
    if mode == AccessMode::ReadWrite {
        options.write(true);
    }
    options.open(path).map_err(|e: std::io::Error| error(&e))?;
    Ok(())
}

/// `fs.promises.lstat(path)`: `Ok(())` when an entry (even a dangling link) is there.
pub fn lstat(path: &str) -> Result<(), (NodeError, bool)> {
    check_nul(path).map_err(|e: NodeError| (e, false))?;
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(()),
        Err(e) => Err((node_errors::from_io(&e, "lstat", Some(path)), node_errors::is_absence(&e))),
    }
}

/// The check inside Pi's `getMutationQueueKey`: `realpath` must succeed or fail with ENOENT/ENOTDIR
/// (a file that does not exist yet); any other failure is the tool's error.
pub fn realpath_check(path: &str) -> Result<(), NodeError> {
    check_nul(path)?;
    match fs::canonicalize(path) {
        Ok(_) => Ok(()),
        Err(e) => match node_errors::linux_errno(&e) {
            Some(ENOENT) | Some(node_errors::ENOTDIR) => Ok(()),
            _ => Err(node_errors::from_io(&e, "realpath", Some(path))),
        },
    }
}

/// `open(path, "r")`.
pub fn open_read(path: &str) -> Result<File, NodeError> {
    check_nul(path)?;
    File::open(path).map_err(|e: std::io::Error| node_errors::from_io(&e, "open", Some(path)))
}

/// Reads up to `max` bytes from the start of `file` (Pi's image sniff and its read of a regular
/// file up to the size it had when opened).
pub fn read_up_to(file: &mut File, max: u64) -> Result<Vec<u8>, NodeError> {
    let mut bytes: Vec<u8> = Vec::new();
    let mut limited = Read::take(file, max);
    limited.read_to_end(&mut bytes).map_err(|e: std::io::Error| node_errors::from_io(&e, "read", None))?;
    Ok(bytes)
}

/// Reads the rest of `file` (a file whose size is reported as 0, such as /proc files, or an unusual
/// range Pi reads whole).
pub fn read_rest(file: &mut File) -> Result<Vec<u8>, NodeError> {
    let mut bytes: Vec<u8> = Vec::new();
    file.read_to_end(&mut bytes).map_err(|e: std::io::Error| node_errors::from_io(&e, "read", None))?;
    Ok(bytes)
}

/// `fs.promises.readFile(path)`.
pub fn read_file(path: &str) -> Result<Vec<u8>, NodeError> {
    let mut file = open_read(path)?;
    read_rest(&mut file)
}

/// `fs.promises.writeFile(path, content, "utf-8")`: create or truncate with mode 0666 & ~umask.
pub fn write_file(path: &str, content: &[u8]) -> Result<(), NodeError> {
    check_nul(path)?;
    let mut file = File::create(path).map_err(|e: std::io::Error| node_errors::from_io(&e, "open", Some(path)))?;
    file.write_all(content).map_err(|e: std::io::Error| node_errors::from_io(&e, "write", None))?;
    file.flush().map_err(|e: std::io::Error| node_errors::from_io(&e, "write", None))
}

/// `fs.promises.mkdir(dir, { recursive: true })`, following Node's `MKDirp`: create the directory,
/// creating missing parents first; an existing directory is fine; the error names the directory
/// whose creation failed.
pub fn mkdir_recursive(dir: &str) -> Result<(), NodeError> {
    check_nul(dir)?;
    let mut pending: Vec<String> = vec![dir.to_string()];
    while let Some(current) = pending.last().cloned() {
        let error = match fs::create_dir(current.as_str()) {
            Ok(()) => {
                pending.pop();
                continue;
            }
            Err(error) => error,
        };
        let errno = node_errors::linux_errno(&error);
        match errno {
            Some(ENOENT) => {
                let parent = crate::paths::dirname(current.as_str());
                if parent == current || pending.len() > MAX_MKDIR_DEPTH {
                    return Err(node_errors::from_io(&error, "mkdir", Some(current.as_str())));
                }
                pending.push(parent);
            }
            Some(node_errors::EACCES) | Some(node_errors::ENOSPC) | Some(node_errors::ENOTDIR) | Some(node_errors::EPERM) => {
                return Err(node_errors::from_io(&error, "mkdir", Some(current.as_str())));
            }
            _ => match fs::metadata(current.as_str()) {
                Ok(metadata) if metadata.is_dir() => {
                    pending.pop();
                }
                Ok(_) => return Err(node_errors::from_errno(EEXIST, "mkdir", Some(current.as_str()))),
                Err(_) => return Err(node_errors::from_io(&error, "mkdir", Some(current.as_str()))),
            },
        }
    }
    Ok(())
}

/// More nested missing directories than any real path has; a guard against a parent loop.
const MAX_MKDIR_DEPTH: usize = 4096;
