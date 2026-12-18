//! The `read` tool on real files: ports of the read cases in Pi's `tools.test.ts` (MIT, Copyright (c)
//! 2026 Earendil Inc.) plus the error texts of Pi's call order. Linux only.

use ri_json::Json;

use crate::checks::samples::{PNG_1X1, tiny_bmp};
use crate::checks::support::{
    TempDir, bypasses_permissions, expect_contains, expect_outcome, make_dir, object, put, quote, sh, with_temp_dir,
};
use crate::read::image_not_supported;
use crate::run_tool;

fn read(dir: &TempDir, path: &str, offset: Option<&str>, limit: Option<&str>) -> crate::ToolOutcome {
    let mut members: Vec<(&str, Json)> = vec![("path", Json::string(path))];
    if let Some(offset) = offset {
        members.push(("offset", Json::Number(offset.to_string())));
    }
    if let Some(limit) = limit {
        members.push(("limit", Json::Number(limit.to_string())));
    }
    run_tool(&dir.context(), "read", &object(members.as_slice()))
}

fn numbered(count: usize, extra: &str) -> String {
    let lines: Vec<String> = (1..=count).map(|i: usize| format!("Line {i}{extra}")).collect();
    lines.join("\n")
}

pub(crate) fn read_text_offset_and_limit() -> Result<(), String> {
    with_temp_dir("read-text", |dir: &TempDir| {
        let file = dir.join("test.txt");
        put(file.as_str(), b"Hello, world!\nLine 2\nLine 3")?;
        expect_outcome("fits", &read(dir, file.as_str(), None, None), "Hello, world!\nLine 2\nLine 3", false)?;
        let hundred = dir.join("hundred.txt");
        put(hundred.as_str(), numbered(100, "").as_bytes())?;
        let tail: Vec<String> = (51..=100).map(|i: usize| format!("Line {i}")).collect();
        expect_outcome("offset 51", &read(dir, hundred.as_str(), Some("51"), None), tail.join("\n").as_str(), false)?;
        let head: Vec<String> = (1..=10).map(|i: usize| format!("Line {i}")).collect();
        let limited = format!("{}\n\n[90 more lines in file. Use offset=11 to continue.]", head.join("\n"));
        expect_outcome("limit 10", &read(dir, hundred.as_str(), None, Some("10")), limited.as_str(), false)?;
        let middle: Vec<String> = (41..=60).map(|i: usize| format!("Line {i}")).collect();
        let both = format!("{}\n\n[40 more lines in file. Use offset=61 to continue.]", middle.join("\n"));
        expect_outcome("offset+limit", &read(dir, hundred.as_str(), Some("41"), Some("20")), both.as_str(), false)?;
        let short = dir.join("short.txt");
        put(short.as_str(), b"Line 1\nLine 2\nLine 3")?;
        let beyond = "Offset 100 is beyond end of file (3 lines total)";
        expect_outcome("beyond", &read(dir, short.as_str(), Some("100"), None), beyond, true)?;
        let fraction = "Offset 100.5 is beyond end of file (3 lines total)";
        expect_outcome("beyond fraction", &read(dir, short.as_str(), Some("100.5"), None), fraction, true)?;
        expect_outcome("limit 2.9", &read(dir, short.as_str(), Some("2"), Some("1.9")), "Line 2\n\n[1 more lines in file. Use offset=3 to continue.]", false)?;
        expect_outcome("huge limit", &read(dir, short.as_str(), Some("2"), Some("1e300")), "Line 2\nLine 3", false)
    })
}

pub(crate) fn read_truncation_notices() -> Result<(), String> {
    with_temp_dir("read-truncation", |dir: &TempDir| {
        let large = dir.join("large.txt");
        put(large.as_str(), numbered(2500, "").as_bytes())?;
        let outcome = read(dir, large.as_str(), None, None);
        expect_contains("lines", &outcome, "\nLine 2000\n\n[Showing lines 1-2000 of 2500. Use offset=2001 to continue.]", false)?;
        if outcome.text.contains("Line 2001") || !outcome.text.starts_with("Line 1\n") {
            return Err("line truncation shows the wrong lines".to_string());
        }
        let bytes = dir.join("large-bytes.txt");
        let padding = format!(": {}", "x".repeat(200));
        put(bytes.as_str(), numbered(500, padding.as_str()).as_bytes())?;
        let outcome = read(dir, bytes.as_str(), None, None);
        expect_contains("bytes", &outcome, "\n\n[Showing lines 1-", false)?;
        expect_contains("bytes", &outcome, " of 500 (50.0KB limit). Use offset=", false)?;
        // A first line over the limit points at bash, with the path as the model gave it.
        put(dir.join("big.txt").as_str(), "y".repeat(60_000).as_bytes())?;
        let outcome = run_tool(&dir.context(), "read", &object(&[("path", Json::string("big.txt"))]));
        let expected = "[Line 1 is 58.6KB, exceeds 50.0KB limit. Use bash: sed -n '1p' big.txt | head -c 51200]";
        expect_outcome("first line too large", &outcome, expected, false)
    })
}

pub(crate) fn read_errors_follow_node() -> Result<(), String> {
    with_temp_dir("read-errors", |dir: &TempDir| {
        let missing = dir.join("nonexistent.txt");
        let text = format!("ENOENT: no such file or directory, access '{missing}'");
        expect_outcome("missing", &read(dir, missing.as_str(), None, None), text.as_str(), true)?;
        make_dir(dir.join("folder").as_str())?;
        let outcome = read(dir, "folder", None, None);
        expect_outcome("directory", &outcome, "EISDIR: illegal operation on a directory, read", true)?;
        put(dir.join("plain").as_str(), b"x")?;
        let under = dir.join("plain/sub.txt");
        let text = format!("ENOTDIR: not a directory, access '{under}'");
        expect_outcome("under a file", &read(dir, "plain/sub.txt", None, None), text.as_str(), true)?;
        sh(format!("ln -s loop {}", quote(dir.join("loop").as_str())).as_str())?;
        let text = format!("ELOOP: too many symbolic links encountered, access '{}'", dir.join("loop"));
        expect_outcome("link loop", &read(dir, "loop", None, None), text.as_str(), true)?;
        // With several spellings, a missing path is reported by the first `lstat`.
        let text = format!("ENOENT: no such file or directory, lstat '{}'", dir.join("it's.txt"));
        expect_outcome("missing, several spellings", &read(dir, "it's.txt", None, None), text.as_str(), true)?;
        let secret = dir.join("secret.txt");
        put(secret.as_str(), b"hidden")?;
        let privileged = bypasses_permissions(dir)?;
        sh(format!("chmod 000 {}", quote(secret.as_str())).as_str())?;
        let outcome = read(dir, secret.as_str(), None, None);
        sh(format!("chmod 600 {}", quote(secret.as_str())).as_str())?;
        if privileged {
            expect_outcome("unreadable, privileged", &outcome, "hidden", false)
        } else {
            let text = format!("EACCES: permission denied, access '{secret}'");
            expect_outcome("unreadable", &outcome, text.as_str(), true)
        }
    })
}

pub(crate) fn read_images_and_encodings() -> Result<(), String> {
    with_temp_dir("read-images", |dir: &TempDir| {
        let png = dir.join("image.txt");
        put(png.as_str(), PNG_1X1)?;
        let text = image_not_supported(png.as_str(), "image/png");
        expect_outcome("png by magic", &read(dir, png.as_str(), None, None), text.as_str(), true)?;
        if !text.contains("not support image") || !text.contains(png.as_str()) {
            return Err(format!("unclear image error: {text}"));
        }
        put(dir.join("image.bmp").as_str(), tiny_bmp().as_slice())?;
        let text = image_not_supported("image.bmp", "image/bmp");
        expect_outcome("bmp", &read(dir, "image.bmp", None, None), text.as_str(), true)?;
        put(dir.join("not-an-image.png").as_str(), b"definitely not a png")?;
        expect_outcome("text .png", &read(dir, "not-an-image.png", None, None), "definitely not a png", false)?;
        put(dir.join("bytes.txt").as_str(), &[0x61, 0xE2, 0x82, 0x0A, 0xEF, 0xBB, 0xBF, 0xFF])?;
        expect_outcome("lossy", &read(dir, "bytes.txt", None, None), "a\u{FFFD}\n\u{FEFF}\u{FFFD}", false)?;
        put(dir.join("bom.txt").as_str(), "\u{FEFF}first\nsecond\n".as_bytes())?;
        expect_outcome("bom kept", &read(dir, "bom.txt", None, None), "\u{FEFF}first\nsecond\n", false)?;
        put(dir.join("empty.txt").as_str(), b"")?;
        expect_outcome("empty", &read(dir, "empty.txt", None, None), "", false)
    })
}

/// `~`, `~/`, relative, absolute and `file://` spellings of one file, and the spelling variants.
pub(crate) fn read_path_forms() -> Result<(), String> {
    with_temp_dir("read-paths", |dir: &TempDir| {
        make_dir(dir.join("home/sub").as_str())?;
        put(dir.join("home/sub/h.txt").as_str(), b"home file")?;
        let url = format!("file://{}", dir.join("home/sub/h%2Etxt"));
        let absolute = dir.join("home/sub/h.txt");
        for path in ["~/sub/h.txt", "home/sub/../sub/h.txt", absolute.as_str(), url.as_str()] {
            expect_outcome(path, &read(dir, path, None, None), "home file", false)?;
        }
        let cjk = "\u{4F1A}\u{8B70}\u{3000}\u{30E1}\u{30E2}.md";
        put(dir.join(cjk).as_str(), b"before: real")?;
        put(dir.join("\u{4F1A}\u{8B70} \u{30E1}\u{30E2}.md").as_str(), b"before: sibling")?;
        expect_outcome("U+3000 name", &read(dir, cjk, None, None), "before: real", false)?;
        put(dir.join("my notes.md").as_str(), b"plain")?;
        expect_outcome("no-break space", &read(dir, "my\u{A0}notes.md", None, None), "plain", false)?;
        put(dir.join("10\u{202F}AM.txt").as_str(), b"needle")?;
        let url = format!("file://{}", dir.join("10 AM.txt").replace(' ', "%20"));
        expect_outcome("screenshot URL", &read(dir, url.as_str(), None, None), "needle", false)
    })
}
