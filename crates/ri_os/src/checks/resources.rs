//! Descriptor hygiene and the private temp file. Linux only.

use std::io::{Read, Seek, SeekFrom, Write};

use crate::checks::support::{capture, expect_code, expect_text, fd_count, inheritable_fd_count, program, shell, text};
use crate::{Capture, Stdin, create_private_temp_file, run};

const SPAWNS: usize = 200;

/// Every run opens up to three pipes; every error path must close them too.
pub(crate) fn no_descriptor_leak() -> Result<(), String> {
    let before = fd_count()?;
    let mut with_stdin = program("true", &[]);
    with_stdin.stdin = Stdin::Bytes(b"unread input".to_vec());
    let missing = program("ri-os-check-no-such-program", &[]);
    for index in 0..SPAWNS {
        let mut sink = Capture::new(64);
        if index % 10 == 9 {
            if run(&missing, &mut sink).is_ok() {
                return Err("a missing program was spawned".to_string());
            }
            continue;
        }
        match run(&with_stdin, &mut sink) {
            Ok(exit) if exit.code == Some(0) => {}
            Ok(exit) => return Err(format!("spawn {index}: true exited with {:?}/{:?}", exit.code, exit.signal)),
            Err(error) => return Err(format!("spawn {index}: {error}")),
        }
    }
    let after = fd_count()?;
    if before == after { Ok(()) } else { Err(format!("{before} descriptors before {SPAWNS} spawns, {after} after")) }
}

/// The child sees 0, 1, 2, the directory `ls` opens, and whatever this process holds without
/// close-on-exec (inherited from whoever started it, not ours): none of our pipe ends.
pub(crate) fn pipe_ends_not_inherited() -> Result<(), String> {
    let inheritable = inheritable_fd_count()?;
    let mut spawn = shell("ls /proc/self/fd", None);
    spawn.stdin = Stdin::Bytes(b"x".to_vec());
    spawn.merge_stderr = false;
    let (exit, out) = capture(&spawn)?;
    expect_code(&exit, Some(0), None)?;
    let listed = text(out.stdout.as_slice());
    let count = listed.lines().count();
    if count == 4 + inheritable {
        Ok(())
    } else {
        Err(format!("child has {count} descriptors ({listed:?}); expected 4 + {inheritable} inheritable"))
    }
}

pub(crate) fn private_temp_file() -> Result<(), String> {
    let mut temp = create_private_temp_file("ri-os-check-", ".log").map_err(|error: crate::OsError| error.to_string())?;
    let path = temp.path.clone();
    let result = inspect_temp_file(&mut temp.file, path.as_path());
    let _ = std::fs::remove_file(path.as_path());
    result
}

fn inspect_temp_file(file: &mut std::fs::File, path: &std::path::Path) -> Result<(), String> {
    let name = path.file_name().and_then(|name: &std::ffi::OsStr| name.to_str()).unwrap_or("");
    if !name.starts_with("ri-os-check-") || !name.ends_with(".log") || name.len() != "ri-os-check-".len() + 6 + 4 {
        return Err(format!("unexpected name {name:?}"));
    }
    if name.contains("XXXXXX") {
        return Err(format!("template not filled in: {name:?}"));
    }
    file.write_all(b"spill").map_err(|error: std::io::Error| format!("write: {error}"))?;
    file.seek(SeekFrom::Start(0)).map_err(|error: std::io::Error| format!("seek: {error}"))?;
    let mut back = String::new();
    file.read_to_string(&mut back).map_err(|error: std::io::Error| format!("read: {error}"))?;
    if back != "spill" {
        return Err(format!("read back {back:?}"));
    }
    let path_text = path.to_str().unwrap_or("");
    let (exit, out) = capture(&program("stat", &["-c", "%a", path_text]))?;
    expect_code(&exit, Some(0), None)?;
    expect_text("mode", out.stdout.as_slice(), "600\n")
}
