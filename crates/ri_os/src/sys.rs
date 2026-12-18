//! Safe wrappers over the libc calls the pump needs. Each handles EINTR/EAGAIN itself and takes the
//! error number from `__errno_location`, never from `io::Error::last_os_error` (unsupported under
//! Rattle, dialect guide 2.4).

use std::ffi::{c_int, c_void};

use crate::error::OsError;
use crate::ffi;

/// An owned file descriptor, closed on drop. Not `Clone`: exactly one owner closes it.
pub(crate) struct Fd {
    raw: c_int,
}

impl Fd {
    pub(crate) fn raw(&self) -> c_int {
        self.raw
    }

    /// Takes ownership of `raw`, which must be an open descriptor that nothing else will close.
    pub(crate) fn from_owned_raw(raw: c_int) -> Fd {
        Fd { raw }
    }
}

impl Drop for Fd {
    fn drop(&mut self) {
        // SAFETY: we own this descriptor and close it exactly once. On Linux the descriptor is
        // released even when close reports EINTR, so it is never retried.
        unsafe { ffi::close(self.raw) };
    }
}

/// A pipe whose two ends are both close-on-exec, created atomically so that no concurrent spawn
/// in another thread can inherit them. Returns (read end, write end).
pub(crate) fn pipe() -> Result<(Fd, Fd), OsError> {
    let mut fds = ffi::PipeFds { read: -1, write: -1 };
    // SAFETY: `fds` is a valid, writable `int[2]`-shaped struct for the duration of the call.
    let result = unsafe { ffi::pipe2(&mut fds as *mut ffi::PipeFds, ffi::O_CLOEXEC) };
    if result != 0 {
        return Err(OsError::Call { call: "pipe2", errno: ffi::errno() });
    }
    Ok((Fd::from_owned_raw(fds.read), Fd::from_owned_raw(fds.write)))
}

pub(crate) enum ReadOutcome {
    Data(usize),
    Eof,
    /// EINTR or EAGAIN: nothing read, try again after the next poll.
    Retry,
}

pub(crate) fn read(fd: &Fd, buffer: &mut [u8]) -> Result<ReadOutcome, OsError> {
    let pointer = buffer.as_mut_ptr() as *mut c_void;
    // SAFETY: `pointer` addresses `buffer.len()` writable bytes that live through the call.
    let count = unsafe { ffi::read(fd.raw, pointer, buffer.len()) };
    if count > 0 {
        return Ok(ReadOutcome::Data(count as usize));
    }
    if count == 0 {
        return Ok(ReadOutcome::Eof);
    }
    let errno = ffi::errno();
    if errno == ffi::EINTR || errno == ffi::EAGAIN {
        return Ok(ReadOutcome::Retry);
    }
    Err(OsError::Call { call: "read", errno })
}

pub(crate) enum WriteOutcome {
    Wrote(usize),
    /// EINTR or EAGAIN: nothing written, try again after the next poll.
    Retry,
    /// EPIPE: the reader is gone. Relies on SIGPIPE being ignored in this process, which both the
    /// rustc runtime and the Rattle runtime do (dialect guide 4.1).
    ReaderGone,
}

pub(crate) fn write(fd: &Fd, bytes: &[u8]) -> Result<WriteOutcome, OsError> {
    let pointer = bytes.as_ptr() as *const c_void;
    // SAFETY: `pointer` addresses `bytes.len()` readable bytes that live through the call.
    let count = unsafe { ffi::write(fd.raw, pointer, bytes.len()) };
    if count >= 0 {
        return Ok(WriteOutcome::Wrote(count as usize));
    }
    let errno = ffi::errno();
    if errno == ffi::EINTR || errno == ffi::EAGAIN {
        return Ok(WriteOutcome::Retry);
    }
    if errno == ffi::EPIPE {
        return Ok(WriteOutcome::ReaderGone);
    }
    Err(OsError::Call { call: "write", errno })
}

/// Waits up to `timeout_ms` for events. EINTR counts as "nothing ready" (the caller loops).
pub(crate) fn poll(fds: &mut [ffi::PollFd], timeout_ms: c_int) -> Result<(), OsError> {
    let count = fds.len() as u64;
    let pointer: *mut ffi::PollFd = fds.as_mut_ptr();
    // SAFETY: `pointer` addresses `count` initialised pollfd structs that live through the call;
    // with count 0 poll reads nothing and only sleeps.
    let result = unsafe { ffi::poll(pointer, count, timeout_ms) };
    if result >= 0 {
        return Ok(());
    }
    let errno = ffi::errno();
    if errno == ffi::EINTR || errno == ffi::EAGAIN {
        return Ok(());
    }
    Err(OsError::Call { call: "poll", errno })
}

/// What `waitpid` said about the child.
#[derive(Clone, Copy)]
pub(crate) enum Waited {
    /// Still running (only from the non-blocking form).
    Running,
    /// Reaped; the raw wait status.
    Status(c_int),
    /// ECHILD: somebody else reaped it (e.g. SIGCHLD is ignored), so the status is lost.
    Lost,
}

pub(crate) fn wait(pid: c_int, block: bool) -> Result<Waited, OsError> {
    let options = if block { 0 } else { ffi::WNOHANG };
    loop {
        let mut status: c_int = 0;
        // SAFETY: `status` is a valid, writable int for the duration of the call.
        let result = unsafe { ffi::waitpid(pid, &mut status as *mut c_int, options) };
        if result == pid {
            return Ok(Waited::Status(status));
        }
        if result == 0 {
            return Ok(Waited::Running);
        }
        let errno = ffi::errno();
        if errno == ffi::ECHILD {
            return Ok(Waited::Lost);
        }
        if errno != ffi::EINTR {
            return Err(OsError::Call { call: "waitpid", errno });
        }
    }
}

/// Sends `signal` to `target` (a pid, or minus a process group id). Returns whether it was sent.
pub(crate) fn kill(target: c_int, signal: c_int) -> bool {
    // SAFETY: kill takes plain integers and touches no memory of ours.
    unsafe { ffi::kill(target, signal) == 0 }
}
