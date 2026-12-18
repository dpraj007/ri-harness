//! The `write` tool on real files: ports of Pi's write cases in `tools.test.ts` (MIT, Copyright (c)
//! 2026 Earendil Inc.) and the error texts of Pi's call order. Linux only.

use ri_json::Json;

use crate::checks::support::{TempDir, expect_file, expect_outcome, exists, make_dir, object, put, quote, sh, with_temp_dir};
use crate::run_tool;

fn write(dir: &TempDir, path: &str, content: &str) -> crate::ToolOutcome {
    run_tool(&dir.context(), "write", &object(&[("path", Json::string(path)), ("content", Json::string(content))]))
}

pub(crate) fn write_creates_and_overwrites() -> Result<(), String> {
    with_temp_dir("write-basic", |dir: &TempDir| {
        let file = dir.join("write-test.txt");
        let text = format!("Successfully wrote to {file}");
        expect_outcome("absolute", &write(dir, file.as_str(), "Test content"), text.as_str(), false)?;
        expect_file(file.as_str(), b"Test content")?;
        expect_outcome("overwrite", &write(dir, file.as_str(), "new"), text.as_str(), false)?;
        expect_file(file.as_str(), b"new")?;
        let nested = "nested/dir/test.txt";
        expect_outcome("nested", &write(dir, nested, "Nested content"), "Successfully wrote to nested/dir/test.txt", false)?;
        expect_file(dir.join(nested).as_str(), b"Nested content")?;
        expect_outcome("tilde", &write(dir, "~/notes.txt", "home"), "Successfully wrote to ~/notes.txt", false)?;
        expect_file(dir.join("home/notes.txt").as_str(), b"home")?;
        let unicode = "caf\u{e9} \u{1F600}\r\n\u{FEFF}";
        expect_outcome("utf-8", &write(dir, "u.txt", unicode), "Successfully wrote to u.txt", false)?;
        expect_file(dir.join("u.txt").as_str(), unicode.as_bytes())?;
        expect_outcome("empty", &write(dir, "./e.txt", ""), "Successfully wrote to ./e.txt", false)?;
        expect_file(dir.join("e.txt").as_str(), b"")
    })
}

/// Pi writes the path as written: no other spelling, Unicode spaces kept.
pub(crate) fn write_uses_the_path_as_written() -> Result<(), String> {
    with_temp_dir("write-spelling", |dir: &TempDir| {
        for name in ["\u{4F1A}\u{8B70}\u{3000}\u{30E1}\u{30E2}.md", "my\u{A0}notes.md"] {
            expect_outcome(name, &write(dir, name, "written"), format!("Successfully wrote to {name}").as_str(), false)?;
            expect_file(dir.join(name).as_str(), b"written")?;
        }
        if exists(dir.join("\u{4F1A}\u{8B70} \u{30E1}\u{30E2}.md").as_str()) || exists(dir.join("my notes.md").as_str()) {
            return Err("write created a plain-space sibling".to_string());
        }
        let screenshot = "Shot 10.00\u{202F}AM.txt";
        put(dir.join(screenshot).as_str(), b"shot")?;
        expect_outcome("plain spelling", &write(dir, "Shot 10.00 AM.txt", "new"), "Successfully wrote to Shot 10.00 AM.txt", false)?;
        expect_file(dir.join(screenshot).as_str(), b"shot")?;
        expect_file(dir.join("Shot 10.00 AM.txt").as_str(), b"new")
    })
}

pub(crate) fn write_errors_follow_node() -> Result<(), String> {
    with_temp_dir("write-errors", |dir: &TempDir| {
        make_dir(dir.join("folder").as_str())?;
        let text = format!("EISDIR: illegal operation on a directory, open '{}'", dir.join("folder"));
        expect_outcome("onto a directory", &write(dir, "folder", "x"), text.as_str(), true)?;
        put(dir.join("plain").as_str(), b"x")?;
        let text = format!("ENOTDIR: not a directory, mkdir '{}'", dir.join("plain/sub"));
        expect_outcome("under a file", &write(dir, "plain/sub/x.txt", "x"), text.as_str(), true)?;
        expect_file(dir.join("plain").as_str(), b"x")?;
        sh(format!("ln -s loop {}", quote(dir.join("loop").as_str())).as_str())?;
        let text = format!("ELOOP: too many symbolic links encountered, realpath '{}'", dir.join("loop/x.txt"));
        expect_outcome("through a link loop", &write(dir, "loop/x.txt", "x"), text.as_str(), true)?;
        let text = format!(
            "The argument 'path' must be a string, Uint8Array, or URL without null bytes. Received '{}'",
            dir.join("a\\x00b")
        );
        expect_outcome("NUL in path", &write(dir, "a\0b", "x"), text.as_str(), true)
    })
}
