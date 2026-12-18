//! Temporary files. The bash tool spills full output to a private file, as Pi does with
//! `${tmpdir}/pi-bash-<hex>.log` (mode 0600).
//!
//! std alone cannot create a file with mode 0600 atomically: `OpenOptionsExt::mode` is a Unix
//! extension that the dialect guide does not list, and creating then `chmod`ing leaves a window in
//! which another user can open the file and keep reading it. `open` with a mode is variadic, which
//! rule 4 forbids. So Linux uses `mkostemps`: one call, O_EXCL, mode 0600, close-on-exec, and a
//! random six-character name part chosen by libc.

use std::fs::File;
use std::path::PathBuf;

use crate::error::OsError;

/// A newly created private file and its path. Deleting it is the caller's job.
#[derive(Debug)]
pub struct TempFile {
    pub file: File,
    pub path: PathBuf,
}

/// The directory for temporary files (`TMPDIR`, else `/tmp`).
pub fn temp_dir() -> PathBuf {
    std::env::temp_dir()
}

/// Creates `<temp_dir>/<prefix>XXXXXX<suffix>` with mode 0600, where libc fills in the six
/// characters from `[A-Za-z0-9]`. `prefix` and `suffix` must not contain `/` or NUL, and the
/// temporary directory's path must be UTF-8.
pub fn create_private_temp_file(prefix: &str, suffix: &str) -> Result<TempFile, OsError> {
    if prefix.contains('/') || suffix.contains('/') {
        return Err(OsError::InvalidInput("temp file prefix or suffix contains '/'".to_string()));
    }
    let Ok(dir) = String::from_utf8(temp_dir().into_os_string().into_encoded_bytes()) else {
        return Err(OsError::InvalidInput("temporary directory path is not UTF-8".to_string()));
    };
    let mut template = String::with_capacity(dir.len() + prefix.len() + suffix.len() + 8);
    template.push_str(dir.as_str());
    if !template.ends_with('/') {
        template.push('/');
    }
    template.push_str(prefix);
    template.push_str("XXXXXX");
    template.push_str(suffix);
    create_from_template(template, suffix.len())
}

#[cfg(target_os = "linux")]
fn create_from_template(template: String, suffix_len: usize) -> Result<TempFile, OsError> {
    use std::ffi::{c_char, c_int};
    use std::os::fd::FromRawFd;

    use crate::ffi;

    let mut bytes: Vec<u8> = crate::cstr::c_string("temp file path", template.as_bytes())?.as_bytes_with_nul().to_vec();
    let pointer = bytes.as_mut_slice().as_mut_ptr() as *mut c_char;
    // SAFETY: `bytes` is a writable, NUL-terminated buffer that outlives the call; libc rewrites
    // exactly the six X characters in place.
    let fd = unsafe { ffi::mkostemps(pointer, suffix_len as c_int, ffi::O_CLOEXEC) };
    if fd < 0 {
        return Err(OsError::Call { call: "mkostemps", errno: ffi::errno() });
    }
    bytes.pop(); // the NUL
    // SAFETY: `fd` was just opened by mkostemps and nothing else owns it; File takes ownership.
    let file = unsafe { File::from_raw_fd(fd) };
    match String::from_utf8(bytes) {
        Ok(path) => Ok(TempFile { file, path: PathBuf::from(path) }),
        Err(_) => Err(OsError::InvalidInput("mkostemps produced a non-UTF-8 name".to_string())),
    }
}

#[cfg(not(target_os = "linux"))]
fn create_from_template(_template: String, _suffix_len: usize) -> Result<TempFile, OsError> {
    Err(OsError::Unsupported("creating a private temp file"))
}
