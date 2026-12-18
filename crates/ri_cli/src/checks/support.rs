//! Helpers shared by the checks.

use std::fs;
use std::path::Path;
use std::path::PathBuf;

/// Fails the check with both values shown when they differ.
pub fn expect_eq(what: &str, actual: &str, expected: &str) -> Result<(), String> {
    if actual == expected {
        Ok(())
    } else {
        Err(format!("{what}: expected {expected:?}, got {actual:?}"))
    }
}

pub fn expect(what: &str, condition: bool) -> Result<(), String> {
    if condition { Ok(()) } else { Err(format!("{what}: condition was false")) }
}

pub fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|item: &&str| String::from(*item)).collect()
}

/// Makes an empty directory with a name no other check or process uses.
pub fn fresh_dir(label: &str) -> Result<PathBuf, String> {
    let base: PathBuf = ri_os::temp_dir();
    for attempt in 0u32..1000u32 {
        let name: String = format!("ri-cli-check-{label}-{}-{attempt}", ri_os::now_unix_millis());
        let path: PathBuf = base.join(name);
        // create_dir fails if the directory exists, which is what makes the name ours.
        if fs::create_dir(&path).is_ok() {
            return Ok(path);
        }
    }
    Err(format!("could not create a temporary directory for {label}"))
}

pub fn write_file(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error: std::io::Error| format!("create {}: {error}", parent.display()))?;
    }
    fs::write(path, content).map_err(|error: std::io::Error| format!("write {}: {error}", path.display()))
}

pub fn remove_dir(path: &Path) {
    let _ = fs::remove_dir_all(path);
}
