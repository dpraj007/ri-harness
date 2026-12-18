//! File-system errors in the text Node.js gives them, because Pi passes `error.message` to the model.
//!
//! Node formats a failed call as `<CODE>: <description>, <syscall> '<path>'` (libuv's error name and
//! message; the path only for calls that take one). The table below is libuv's (`uv-common.c`) for
//! the Linux errno values a file tool can meet. Errors are built from `raw_os_error()` (and
//! `kind()` where no errno exists), never from the OS message text, which differs between libcs.

use std::io;

/// An error as a Node.js file-system call reports it: `code` is `error.code`, `message` is
/// `error.message`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeError {
    pub code: String,
    pub message: String,
}

/// `(errno, libuv name, libuv message)` for Linux (the generic errno numbers x86-64 and arm64 share).
const ERRNO_TABLE: &[(i32, &str, &str)] = &[
    (1, "EPERM", "operation not permitted"),
    (2, "ENOENT", "no such file or directory"),
    (3, "ESRCH", "no such process"),
    (4, "EINTR", "interrupted system call"),
    (5, "EIO", "i/o error"),
    (6, "ENXIO", "no such device or address"),
    (7, "E2BIG", "argument list too long"),
    (9, "EBADF", "bad file descriptor"),
    (11, "EAGAIN", "resource temporarily unavailable"),
    (12, "ENOMEM", "not enough memory"),
    (13, "EACCES", "permission denied"),
    (14, "EFAULT", "bad address in system call argument"),
    (16, "EBUSY", "resource busy or locked"),
    (17, "EEXIST", "file already exists"),
    (18, "EXDEV", "cross-device link not permitted"),
    (19, "ENODEV", "no such device"),
    (20, "ENOTDIR", "not a directory"),
    (21, "EISDIR", "illegal operation on a directory"),
    (22, "EINVAL", "invalid argument"),
    (23, "ENFILE", "file table overflow"),
    (24, "EMFILE", "too many open files"),
    (25, "ENOTTY", "inappropriate ioctl for device"),
    (26, "ETXTBSY", "text file is busy"),
    (27, "EFBIG", "file too large"),
    (28, "ENOSPC", "no space left on device"),
    (29, "ESPIPE", "invalid seek"),
    (30, "EROFS", "read-only file system"),
    (31, "EMLINK", "too many links"),
    (32, "EPIPE", "broken pipe"),
    (34, "ERANGE", "result too large"),
    (36, "ENAMETOOLONG", "name too long"),
    (38, "ENOSYS", "function not implemented"),
    (39, "ENOTEMPTY", "directory not empty"),
    (40, "ELOOP", "too many symbolic links encountered"),
    (61, "ENODATA", "no data available"),
    (75, "EOVERFLOW", "value too large for defined data type"),
    (84, "EILSEQ", "illegal byte sequence"),
    (95, "ENOTSUP", "operation not supported on socket"),
    (110, "ETIMEDOUT", "connection timed out"),
    (122, "EDQUOT", "disk quota exceeded"),
    (125, "ECANCELED", "operation canceled"),
];

/// Node's error for an unmapped errno.
const UNKNOWN: (&str, &str) = ("UNKNOWN", "unknown error");

pub const ENOENT: i32 = 2;
pub const EACCES: i32 = 13;
pub const EEXIST: i32 = 17;
pub const ENOTDIR: i32 = 20;
pub const EISDIR: i32 = 21;
pub const EPERM: i32 = 1;
pub const ENOSPC: i32 = 28;

/// libuv's name and message for a Linux errno.
pub fn errno_text(errno: i32) -> (&'static str, &'static str) {
    for (number, name, message) in ERRNO_TABLE {
        if *number == errno {
            return (name, message);
        }
    }
    UNKNOWN
}

/// The Linux errno of an I/O error. On Linux this is `raw_os_error()`; elsewhere (development hosts)
/// the raw code is not a Linux errno, so the common kinds are mapped instead.
pub fn linux_errno(error: &io::Error) -> Option<i32> {
    if cfg!(target_os = "linux")
        && let Some(raw) = error.raw_os_error()
    {
        return Some(raw);
    }
    match error.kind() {
        io::ErrorKind::NotFound => Some(ENOENT),
        io::ErrorKind::PermissionDenied => Some(EACCES),
        io::ErrorKind::AlreadyExists => Some(EEXIST),
        _ => None,
    }
}

/// The error Node reports when `syscall` fails with `errno`, on `path` if the call takes one.
pub fn from_errno(errno: i32, syscall: &str, path: Option<&str>) -> NodeError {
    let (code, description) = errno_text(errno);
    let mut message = format!("{code}: {description}, {syscall}");
    if let Some(path) = path {
        message.push_str(" '");
        message.push_str(path);
        message.push('\'');
    }
    NodeError { code: code.to_string(), message }
}

/// `from_errno` for an `io::Error`. An error without an errno becomes Node's UNKNOWN error.
pub fn from_io(error: &io::Error, syscall: &str, path: Option<&str>) -> NodeError {
    match linux_errno(error) {
        Some(errno) => from_errno(errno, syscall, path),
        None => from_errno(-1, syscall, path),
    }
}

/// Whether `error` says the path names nothing (Pi's `isAbsence`: code ENOENT only).
pub fn is_absence(error: &io::Error) -> bool {
    linux_errno(error) == Some(ENOENT)
}

/// Node's error for a path with a NUL byte, which it refuses before any system call.
pub fn nul_in_path(path: &str) -> NodeError {
    NodeError {
        code: "ERR_INVALID_ARG_VALUE".to_string(),
        message: format!(
            "The argument 'path' must be a string, Uint8Array, or URL without null bytes. Received {}",
            inspect_string(path)
        ),
    }
}

/// Node's `util.inspect` of a string: single quotes unless the text holds one and no double quote,
/// with control characters escaped.
pub fn inspect_string(text: &str) -> String {
    let quote = if !text.contains('\'') {
        '\''
    } else if !text.contains('"') {
        '"'
    } else if !text.contains('`') && !text.contains("${") {
        '`'
    } else {
        '\''
    };
    let mut out = String::with_capacity(text.len() + 2);
    out.push(quote);
    for c in text.chars() {
        match c {
            '\u{8}' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\u{c}' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            '\\' => out.push_str("\\\\"),
            _ if c == quote => {
                out.push('\\');
                out.push(c);
            }
            _ if (c as u32) < 0x20 || c as u32 == 0x7F => {
                out.push_str(&format!("\\x{:02X}", c as u32));
            }
            _ => out.push(c),
        }
    }
    out.push(quote);
    out
}
