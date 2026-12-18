//! Every libc declaration, constant and struct layout of the crate, in one audited place. Linux only.
//!
//! No `libc` crate (no crates.io dependencies), so these are written by hand for glibc on x86-64 and
//! aarch64 Linux. Every value below was printed by a C program (`sizeof`, `_Alignof`, `offsetof` and
//! the header macros) compiled against glibc 2.36 on both architectures (Debian bookworm), and agrees
//! with the kernel's asm-generic headers, which both architectures use for these numbers.
//!
//! Rattle's FFI rules (dialect guide 4.1, rule 4): `unsafe extern "C"` blocks, raw pointers and
//! integers only (no slices, `&str`, tuples, arrays by value or `Option<*const T>`), no variadic
//! functions (so no `open` or `fcntl`), no extern statics (so no `environ`/`errno`), no `#[link]`,
//! and `c_char`/`c_int` aliases because `c_char` is i8 on x86-64 and u8 on aarch64.

use std::ffi::{c_char, c_int, c_void};

/// `posix_spawnattr_t`: glibc 336 bytes, align 8 (short flags, pid, two sigset_t, sched_param,
/// int policy, int pad[16]); musl also 336. Over-sized to 512: libc only touches its own size.
#[repr(C)]
pub(crate) struct SpawnAttr {
    pub opaque: [u64; 64],
}

/// `posix_spawn_file_actions_t`: glibc 80 bytes, align 8 (int, int, pointer, int pad[16]); musl 80.
/// Over-sized to 256.
#[repr(C)]
pub(crate) struct FileActions {
    pub opaque: [u64; 32],
}

/// `sigset_t`: glibc 128 bytes, align 8 (`unsigned long __val[1024 / 64]`); musl 128 too. Exact size:
/// libc only ever writes 128 bytes into it.
#[repr(C)]
pub(crate) struct SigSet {
    pub bits: [u64; 16],
}

/// `struct pollfd`: 8 bytes, align 4; fd at 0, events at 4, revents at 6. Must be exact: `poll`
/// takes an array of these.
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct PollFd {
    pub fd: c_int,
    pub events: i16,
    pub revents: i16,
}

/// `int pipefd[2]` of `pipe2`, as a struct so no array crosses the boundary.
#[repr(C)]
pub(crate) struct PipeFds {
    pub read: c_int,
    pub write: c_int,
}

// <spawn.h>, type `short`.
pub(crate) const POSIX_SPAWN_SETPGROUP: i16 = 0x02;
pub(crate) const POSIX_SPAWN_SETSIGDEF: i16 = 0x04;
pub(crate) const POSIX_SPAWN_SETSIGMASK: i16 = 0x08;

// <signal.h>: asm-generic numbering, the same on x86-64.
pub(crate) const SIGKILL: c_int = 9;
pub(crate) const SIGPIPE: c_int = 13;

// <fcntl.h>: asm-generic values, the same on x86-64.
pub(crate) const O_RDONLY: c_int = 0;
pub(crate) const O_CLOEXEC: c_int = 0o2000000;

// <poll.h>, type `short`.
pub(crate) const POLLIN: i16 = 0x001;
pub(crate) const POLLOUT: i16 = 0x004;
pub(crate) const POLLERR: i16 = 0x008;
pub(crate) const POLLHUP: i16 = 0x010;
pub(crate) const POLLNVAL: i16 = 0x020;

// <errno.h>: asm-generic errno-base.h, the same on x86-64.
pub(crate) const ENOENT: c_int = 2;
pub(crate) const EINTR: c_int = 4;
pub(crate) const ECHILD: c_int = 10;
pub(crate) const EAGAIN: c_int = 11;
pub(crate) const EPIPE: c_int = 32;

// <sys/wait.h>.
pub(crate) const WNOHANG: c_int = 1;

/// <limits.h> PIPE_BUF. A write of at most this many bytes to a pipe that `poll` reported writable
/// does not block on Linux: POLLOUT means at least one free page-sized slot.
pub(crate) const PIPE_BUF: usize = 4096;

unsafe extern "C" {
    pub(crate) fn __errno_location() -> *mut c_int;

    pub(crate) fn posix_spawn_file_actions_init(actions: *mut FileActions) -> c_int;
    pub(crate) fn posix_spawn_file_actions_destroy(actions: *mut FileActions) -> c_int;
    pub(crate) fn posix_spawn_file_actions_adddup2(actions: *mut FileActions, fd: c_int, new_fd: c_int) -> c_int;
    pub(crate) fn posix_spawn_file_actions_addopen(
        actions: *mut FileActions,
        fd: c_int,
        path: *const c_char,
        flags: c_int,
        mode: u32,
    ) -> c_int;
    pub(crate) fn posix_spawnattr_init(attr: *mut SpawnAttr) -> c_int;
    pub(crate) fn posix_spawnattr_destroy(attr: *mut SpawnAttr) -> c_int;
    pub(crate) fn posix_spawnattr_setflags(attr: *mut SpawnAttr, flags: i16) -> c_int;
    pub(crate) fn posix_spawnattr_setpgroup(attr: *mut SpawnAttr, group: c_int) -> c_int;
    pub(crate) fn posix_spawnattr_setsigdefault(attr: *mut SpawnAttr, set: *const SigSet) -> c_int;
    pub(crate) fn posix_spawnattr_setsigmask(attr: *mut SpawnAttr, set: *const SigSet) -> c_int;
    pub(crate) fn sigemptyset(set: *mut SigSet) -> c_int;
    pub(crate) fn sigaddset(set: *mut SigSet, signal: c_int) -> c_int;
    pub(crate) fn posix_spawnp(
        pid: *mut c_int,
        file: *const c_char,
        actions: *const FileActions,
        attr: *const SpawnAttr,
        argv: *const *const c_char,
        envp: *const *const c_char,
    ) -> c_int;

    pub(crate) fn waitpid(pid: c_int, status: *mut c_int, options: c_int) -> c_int;
    pub(crate) fn kill(pid: c_int, signal: c_int) -> c_int;
    /// `nfds_t` is `unsigned long`: 8 bytes on both targets.
    pub(crate) fn poll(fds: *mut PollFd, count: u64, timeout_ms: c_int) -> c_int;
    pub(crate) fn pipe2(fds: *mut PipeFds, flags: c_int) -> c_int;
    pub(crate) fn read(fd: c_int, buf: *mut c_void, count: usize) -> isize;
    pub(crate) fn write(fd: c_int, buf: *const c_void, count: usize) -> isize;
    pub(crate) fn close(fd: c_int) -> c_int;
    /// Replaces the six `X`s before the suffix and creates the file with O_RDWR|O_CREAT|O_EXCL and
    /// mode 0600, plus `flags` (O_CLOEXEC). glibc >= 2.11. Not variadic, unlike `open`.
    pub(crate) fn mkostemps(template: *mut c_char, suffix_len: c_int, flags: c_int) -> c_int;
}

/// The calling thread's errno. Read it right after the failing call, before anything else can
/// change it.
pub(crate) fn errno() -> c_int {
    // SAFETY: __errno_location always returns a valid pointer to this thread's errno.
    unsafe { *__errno_location() }
}
