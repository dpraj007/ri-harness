//! Starts the child with `posix_spawnp`. Linux only.
//!
//! `posix_spawnp` rather than fork/exec: it returns once, runs only libc code in the child, and can
//! reset signal dispositions and the mask (dialect guide 4.1). glibc reports exec failures (e.g.
//! ENOENT) through its return value.

use std::ffi::{CString, c_char, c_int};
use std::path::Path;

use crate::cstr::{CommandStrings, c_string};
use crate::error::OsError;
use crate::ffi;
use crate::sys::{self, Fd};
use crate::types::{Spawn, Stdin};

/// A started child and the parent's ends of its pipes.
pub(crate) struct Child {
    pub pid: c_int,
    /// Write end of the child's stdin, when stdin is `Bytes`.
    pub stdin: Option<Fd>,
    pub stdout: Fd,
    /// Read end of the child's stderr, unless it is merged into stdout.
    pub stderr: Option<Fd>,
}

/// Which parent descriptor becomes each of the child's 0, 1 and 2.
struct Plan {
    /// None: open /dev/null.
    stdin: Option<c_int>,
    stdout: c_int,
    stderr: c_int,
    own_group: bool,
}

pub(crate) fn start(spawn: &Spawn, strings: &CommandStrings) -> Result<Child, OsError> {
    if !program_exists(spawn.program.as_str()) {
        return Err(OsError::Spawn { program: spawn.program.clone(), errno: ffi::ENOENT });
    }
    let (out_read, out_write) = sys::pipe()?;
    let err_pipe: Option<(Fd, Fd)> = if spawn.merge_stderr { None } else { Some(sys::pipe()?) };
    let in_pipe: Option<(Fd, Fd)> = match spawn.stdin {
        Stdin::Null => None,
        Stdin::Bytes(_) => Some(sys::pipe()?),
    };
    let stderr_source = match &err_pipe {
        Some((_, write_end)) => write_end.raw(),
        None => out_write.raw(),
    };
    let plan = Plan {
        stdin: in_pipe.as_ref().map(|pair: &(Fd, Fd)| pair.0.raw()),
        stdout: out_write.raw(),
        stderr: stderr_source,
        own_group: spawn.own_process_group,
    };
    let pid = spawn_with(&plan, strings)?;
    // The child-side ends drop here, so EOF reaches us once every writer in the child is gone.
    drop(out_write);
    Ok(Child {
        pid,
        stdin: in_pipe.map(|pair: (Fd, Fd)| pair.1),
        stdout: out_read,
        stderr: err_pipe.map(|pair: (Fd, Fd)| pair.0),
    })
}

/// Looks for `program` the way `posix_spawnp` will: as a path if it contains `/`, else in each
/// directory of this process's PATH (glibc's default `/bin:/usr/bin` when unset; an empty entry is
/// the current directory). Done up front because a `posix_spawn` built on plain fork (glibc before
/// 2.24, and glibc under qemu-user, which cannot emulate CLONE_VFORK) cannot report an exec failure:
/// the child just exits with 127, which looks like a command's own result.
fn program_exists(program: &str) -> bool {
    if program.contains('/') {
        return Path::new(program).is_file();
    }
    let path = match std::env::var_os("PATH") {
        Some(value) => match String::from_utf8(value.into_encoded_bytes()) {
            Ok(text) => text,
            Err(_) => return true, // cannot search it here; let posix_spawnp decide
        },
        None => "/bin:/usr/bin".to_string(),
    };
    for dir in path.split(':') {
        let dir = if dir.is_empty() { "." } else { dir };
        if Path::new(dir).join(program).is_file() {
            return true;
        }
    }
    false
}

/// argv or envp: pointers into `owned`, then a null. `owned` must outlive the result.
fn pointer_list(owned: &[CString]) -> Vec<*const c_char> {
    let mut list: Vec<*const c_char> = Vec::with_capacity(owned.len() + 1);
    for item in owned {
        list.push(item.as_c_str().as_ptr());
    }
    list.push(std::ptr::null::<c_char>());
    list
}

fn spawn_with(plan: &Plan, strings: &CommandStrings) -> Result<c_int, OsError> {
    // Our pipe ends are dup2'ed onto 0, 1 and 2 in order. If one of them were itself below 3 (the
    // parent's standard descriptors closed), an earlier dup2 could overwrite it.
    let sources = [plan.stdin.unwrap_or(3), plan.stdout, plan.stderr];
    if sources.iter().any(|fd: &c_int| *fd < 3) {
        return Err(OsError::InvalidInput("descriptors 0-2 of this process are closed".to_string()));
    }
    let dev_null = c_string("path", b"/dev/null")?;
    let argv = pointer_list(strings.argv.as_slice());
    let envp = pointer_list(strings.envp.as_slice());
    let mut actions = ffi::FileActions { opaque: [0u64; 32] };
    let mut attr = ffi::SpawnAttr { opaque: [0u64; 64] };
    let actions_ptr = &mut actions as *mut ffi::FileActions;
    let attr_ptr = &mut attr as *mut ffi::SpawnAttr;
    // SAFETY: both point to zeroed buffers at least as large and aligned as glibc's types (ffi.rs).
    let init = unsafe { ffi::posix_spawn_file_actions_init(actions_ptr) };
    check("posix_spawn_file_actions_init", init)?;
    // SAFETY: as above.
    let init = unsafe { ffi::posix_spawnattr_init(attr_ptr) };
    if init != 0 {
        // SAFETY: `actions` was initialised just above and is destroyed once.
        unsafe { ffi::posix_spawn_file_actions_destroy(actions_ptr) };
        return Err(OsError::Call { call: "posix_spawnattr_init", errno: init });
    }
    let mut pid: c_int = 0;
    let mut result = configure(actions_ptr, attr_ptr, plan, &dev_null);
    if result.is_ok() {
        // SAFETY: every pointer is valid for the call: `pid` is writable, the program and the
        // argv/envp strings are owned by `strings` and `dev_null`, which outlive it, both lists
        // end in a null, and `actions`/`attr` are initialised.
        let code = unsafe {
            ffi::posix_spawnp(
                &mut pid as *mut c_int,
                strings.program.as_c_str().as_ptr(),
                actions_ptr as *const ffi::FileActions,
                attr_ptr as *const ffi::SpawnAttr,
                argv.as_slice().as_ptr(),
                envp.as_slice().as_ptr(),
            )
        };
        if code != 0 {
            result = Err(OsError::Spawn { program: strings.name.clone(), errno: code });
        }
    }
    // SAFETY: both were initialised above and are destroyed exactly once.
    unsafe {
        ffi::posix_spawn_file_actions_destroy(actions_ptr);
        ffi::posix_spawnattr_destroy(attr_ptr);
    }
    match result {
        Ok(()) => Ok(pid),
        Err(error) => Err(error),
    }
}

/// Fills in the file actions and attributes. Plain functions rather than a closure inside `unsafe`
/// (the guide's sketch), which section 4.2 lists as a risk under Rattle.
fn configure(
    actions: *mut ffi::FileActions,
    attr: *mut ffi::SpawnAttr,
    plan: &Plan,
    dev_null: &CString,
) -> Result<(), OsError> {
    match plan.stdin {
        Some(fd) => add_dup2(actions, fd, 0)?,
        None => add_open_read(actions, 0, dev_null)?,
    }
    // dup2 clears close-on-exec on the target; the pipe's own descriptors stay close-on-exec.
    add_dup2(actions, plan.stdout, 1)?;
    add_dup2(actions, plan.stderr, 2)?;
    set_signals(attr)?;
    let mut flags = ffi::POSIX_SPAWN_SETSIGDEF | ffi::POSIX_SPAWN_SETSIGMASK;
    if plan.own_group {
        // Group 0: the child's own pid becomes its process group id.
        // SAFETY: `attr` is initialised and lives through the call.
        let code = unsafe { ffi::posix_spawnattr_setpgroup(attr, 0) };
        check("posix_spawnattr_setpgroup", code)?;
        flags |= ffi::POSIX_SPAWN_SETPGROUP;
    }
    // SAFETY: `attr` is initialised and lives through the call.
    let code = unsafe { ffi::posix_spawnattr_setflags(attr, flags) };
    check("posix_spawnattr_setflags", code)
}

fn add_dup2(actions: *mut ffi::FileActions, fd: c_int, target: c_int) -> Result<(), OsError> {
    // SAFETY: `actions` is initialised and lives through the call; `fd` is an open pipe end of ours.
    let code = unsafe { ffi::posix_spawn_file_actions_adddup2(actions, fd, target) };
    check("posix_spawn_file_actions_adddup2", code)
}

fn add_open_read(actions: *mut ffi::FileActions, target: c_int, path: &CString) -> Result<(), OsError> {
    // SAFETY: `actions` is initialised; `path` is NUL-terminated and glibc copies it.
    let code = unsafe {
        ffi::posix_spawn_file_actions_addopen(actions, target, path.as_c_str().as_ptr(), ffi::O_RDONLY, 0)
    };
    check("posix_spawn_file_actions_addopen", code)
}

/// The child starts with an empty signal mask and SIGPIPE at its default action. Both runtimes
/// ignore SIGPIPE, and an ignored disposition survives exec (dialect guide 4.1).
fn set_signals(attr: *mut ffi::SpawnAttr) -> Result<(), OsError> {
    let mut defaults = ffi::SigSet { bits: [0u64; 16] };
    let mut empty = ffi::SigSet { bits: [0u64; 16] };
    // SAFETY: `empty` is a valid, writable sigset for the call.
    check_errno("sigemptyset", unsafe { ffi::sigemptyset(&mut empty as *mut ffi::SigSet) })?;
    // SAFETY: `defaults` is a valid, writable sigset for the call.
    check_errno("sigemptyset", unsafe { ffi::sigemptyset(&mut defaults as *mut ffi::SigSet) })?;
    // SAFETY: `defaults` is a valid, initialised sigset for the call.
    check_errno("sigaddset", unsafe { ffi::sigaddset(&mut defaults as *mut ffi::SigSet, ffi::SIGPIPE) })?;
    // SAFETY: `attr` is initialised; glibc copies the set before returning.
    let code = unsafe { ffi::posix_spawnattr_setsigdefault(attr, &defaults as *const ffi::SigSet) };
    check("posix_spawnattr_setsigdefault", code)?;
    // SAFETY: `attr` is initialised; glibc copies the set before returning.
    let code = unsafe { ffi::posix_spawnattr_setsigmask(attr, &empty as *const ffi::SigSet) };
    check("posix_spawnattr_setsigmask", code)
}

/// The posix_spawn family returns an error number instead of setting errno.
fn check(call: &'static str, code: c_int) -> Result<(), OsError> {
    if code == 0 { Ok(()) } else { Err(OsError::Call { call, errno: code }) }
}

/// The sigset functions return -1 and set errno.
fn check_errno(call: &'static str, code: c_int) -> Result<(), OsError> {
    if code == 0 { Ok(()) } else { Err(OsError::Call { call, errno: ffi::errno() }) }
}
