//! Text helpers and argument errors, without the file system. Expected values that depend on
//! JavaScript or Node.js were taken from Node 22 (the version Pi 1.10.0 was recorded with).

use ri_json::Json;

use crate::checks::samples::{PNG_1X1, animated_png, tiny_bmp};
use crate::checks::support::{call, expect_outcome};
use crate::image::detect_image_mime_type;
use crate::js_number::js_number_text;
use crate::node_errors::{from_errno, inspect_string, nul_in_path};
use crate::{ToolContext, run_tool};

/// `String(Number(text))` in JavaScript.
pub(crate) fn js_number_text_matches_javascript() -> Result<(), String> {
    let cases: &[(&str, &str)] = &[
        ("5", "5"),
        ("100.0", "100"),
        ("5.000", "5"),
        ("0.05", "0.05"),
        ("1e-7", "1e-7"),
        ("1.5E3", "1500"),
        ("2147483.647", "2147483.647"),
        ("0.000001", "0.000001"),
        ("0.0000015", "0.0000015"),
        ("1e21", "1e+21"),
        ("123456789012", "123456789012"),
        ("0.30000000000000004", "0.30000000000000004"),
        ("0.1000000000000000055511151231257827", "0.1"),
        ("-0", "0"),
        ("-2.5", "-2.5"),
        ("1e400", "Infinity"),
    ];
    for (text, expected) in cases {
        let value = Json::Number(text.to_string()).as_f64();
        let actual = js_number_text(text, value);
        let matches = match &actual {
            Some(text) => text.as_str() == *expected,
            None => false,
        };
        if !matches {
            return Err(format!("String({text}): expected {expected:?}, got {actual:?}"));
        }
    }
    Ok(())
}

/// Node's error messages, as probed in Node 22 on Linux.
pub(crate) fn node_error_texts() -> Result<(), String> {
    let cases: Vec<(String, &str)> = vec![
        (from_errno(2, "access", Some("/w/missing.txt")).message, "ENOENT: no such file or directory, access '/w/missing.txt'"),
        (from_errno(20, "access", Some("/w/f/sub")).message, "ENOTDIR: not a directory, access '/w/f/sub'"),
        (from_errno(13, "access", Some("/w/none")).message, "EACCES: permission denied, access '/w/none'"),
        (from_errno(40, "realpath", Some("/w/loop")).message, "ELOOP: too many symbolic links encountered, realpath '/w/loop'"),
        (from_errno(21, "read", None).message, "EISDIR: illegal operation on a directory, read"),
        (from_errno(21, "open", Some("/w/dir")).message, "EISDIR: illegal operation on a directory, open '/w/dir'"),
        (from_errno(17, "mkdir", Some("/w/f")).message, "EEXIST: file already exists, mkdir '/w/f'"),
        (from_errno(9999, "open", Some("/x")).message, "UNKNOWN: unknown error, open '/x'"),
        (
            nul_in_path("/tmp/a\0b").message,
            "The argument 'path' must be a string, Uint8Array, or URL without null bytes. Received '/tmp/a\\x00b'",
        ),
        (
            nul_in_path("/tmp/a\0b'q\n").message,
            "The argument 'path' must be a string, Uint8Array, or URL without null bytes. Received \"/tmp/a\\x00b'q\\n\"",
        ),
        (inspect_string("both ' and \""), "`both ' and \"`"),
    ];
    for (actual, expected) in cases {
        if actual.as_str() != expected {
            return Err(format!("expected {expected:?}, got {actual:?}"));
        }
    }
    let code = from_errno(13, "access", Some("/x")).code;
    if code != "EACCES" {
        return Err(format!("code: expected EACCES, got {code}"));
    }
    Ok(())
}

/// Node's `Buffer.toString("utf8")` replaces each maximal invalid subpart with one U+FFFD, and so does
/// `String::from_utf8_lossy`. Expected code points probed in Node 22.
pub(crate) fn lossy_utf8_matches_node() -> Result<(), String> {
    let cases: &[(&[u8], &str)] = &[
        (&[0xE2, 0x82], "\u{FFFD}"),
        (&[0xF0, 0x80], "\u{FFFD}\u{FFFD}"),
        (&[0xED, 0xA0, 0x80], "\u{FFFD}\u{FFFD}\u{FFFD}"),
        (&[0xC0, 0x80], "\u{FFFD}\u{FFFD}"),
        (&[0xF4, 0x90, 0x80, 0x80], "\u{FFFD}\u{FFFD}\u{FFFD}\u{FFFD}"),
        (&[0xE2], "\u{FFFD}"),
        (&[0xFF], "\u{FFFD}"),
        (&[0xE2, 0x82, 0xAC], "\u{20AC}"),
        (&[0xF0, 0x9F, 0x98, 0x80], "\u{1F600}"),
        (&[0xF0, 0x9F, 0x98], "\u{FFFD}"),
        (&[0x80], "\u{FFFD}"),
        (&[0xEF, 0xBB, 0xBF, 0x41], "\u{FEFF}A"),
        (&[0xC3], "\u{FFFD}"),
        (&[0xE0, 0xA0], "\u{FFFD}"),
        (&[0xE0, 0x80], "\u{FFFD}\u{FFFD}"),
        (&[0xF8, 0x88, 0x80, 0x80], "\u{FFFD}\u{FFFD}\u{FFFD}\u{FFFD}"),
        (&[0xFE], "\u{FFFD}"),
        (&[0xF0, 0x90, 0x80, 0x80], "\u{10000}"),
        (&[0x61, 0xE2, 0x82, 0x62, 0xF0, 0x9F, 0x63], "a\u{FFFD}b\u{FFFD}c"),
    ];
    for (bytes, expected) in cases {
        let actual = String::from_utf8_lossy(bytes).into_owned();
        if actual.as_str() != *expected {
            return Err(format!("{bytes:02X?}: expected {expected:?}, got {actual:?}"));
        }
    }
    Ok(())
}

/// Pi's `detectSupportedImageMimeType`.
pub(crate) fn image_detection() -> Result<(), String> {
    let bmp = tiny_bmp();
    let animated = animated_png();
    let mut webp: Vec<u8> = b"RIFF\x24\x00\x00\x00WEBPVP8 ".to_vec();
    webp.extend_from_slice(&[0u8; 20]);
    let cases: Vec<(&str, &[u8], Option<&str>)> = vec![
        ("png", PNG_1X1, Some("image/png")),
        ("animated png", animated.as_slice(), None),
        ("png signature only", PNG_1X1.get(..8).unwrap_or(&[]), None),
        ("bmp", bmp.as_slice(), Some("image/bmp")),
        ("bmp header only", b"BM not really", None),
        ("jpeg", &[0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10], Some("image/jpeg")),
        ("jpeg-ls", &[0xFF, 0xD8, 0xFF, 0xF7, 0x00], None),
        ("gif", b"GIF89a\x01\x00", Some("image/gif")),
        ("gif87", b"GIF87a", Some("image/gif")),
        ("webp", webp.as_slice(), Some("image/webp")),
        ("text", b"definitely not a png", None),
        ("empty", b"", None),
    ];
    for (what, bytes, expected) in cases {
        let actual = detect_image_mime_type(bytes);
        if actual != expected {
            return Err(format!("{what}: expected {expected:?}, got {actual:?}"));
        }
    }
    Ok(())
}

fn nowhere() -> ToolContext {
    ToolContext {
        cwd: std::path::PathBuf::from("/nonexistent-ri-tools-check-dir"),
        env: Vec::new(),
        home: None,
    }
}

/// Unknown tools and arguments that slipped past validation give error results, never a panic. All of
/// these fail before touching the file system or spawning anything.
pub(crate) fn argument_errors() -> Result<(), String> {
    let context = nowhere();
    let unknown = run_tool(&context, "grep", &Json::object());
    expect_outcome("unknown tool", &unknown, "Tool grep not found", true)?;
    let cases: &[(&str, &str, &str)] = &[
        ("read", "{}", "Validation failed for tool \"read\":\n  - path: missing\n\nReceived arguments:\n{}"),
        (
            "read",
            "{\"path\":5}",
            "Validation failed for tool \"read\":\n  - path: expected string, got number\n\nReceived arguments:\n{\n  \"path\": 5\n}",
        ),
        ("read", "[1]", "Validation failed for tool \"read\":\n  - root: expected object, got array\n\nReceived arguments:\n[\n  1\n]"),
        (
            "read",
            "{\"path\":\"a\",\"offset\":\"2\"}",
            "Validation failed for tool \"read\":\n  - offset: expected number, got string\n\nReceived arguments:\n{\n  \"path\": \"a\",\n  \"offset\": \"2\"\n}",
        ),
        (
            "write",
            "{\"path\":\"a\"}",
            "Validation failed for tool \"write\":\n  - content: missing\n\nReceived arguments:\n{\n  \"path\": \"a\"\n}",
        ),
        ("edit", "{\"path\":\"a\",\"edits\":[]}", "Edit tool input is invalid. edits must contain at least one replacement."),
        (
            "edit",
            "{\"path\":\"a\"}",
            "Validation failed for tool \"edit\":\n  - edits: missing\n\nReceived arguments:\n{\n  \"path\": \"a\"\n}",
        ),
        (
            "edit",
            "{\"path\":\"a\",\"edits\":\"not json\"}",
            "Validation failed for tool \"edit\":\n  - edits: expected array, got string\n\nReceived arguments:\n{\n  \"path\": \"a\",\n  \"edits\": \"not json\"\n}",
        ),
        (
            "edit",
            "{\"path\":\"a\",\"edits\":[{\"oldText\":\"x\"}]}",
            "Validation failed for tool \"edit\":\n  - edits.0.newText: missing\n\nReceived arguments:\n{\n  \"path\": \"a\",\n  \"edits\": [\n    {\n      \"oldText\": \"x\"\n    }\n  ]\n}",
        ),
        ("bash", "{\"command\":\"true\",\"timeout\":0}", ri_text::INVALID_TIMEOUT_ERROR),
        ("bash", "{\"command\":\"true\",\"timeout\":-1}", ri_text::INVALID_TIMEOUT_ERROR),
        ("bash", "{\"command\":\"true\",\"timeout\":1e400}", ri_text::INVALID_TIMEOUT_ERROR),
        ("bash", "{\"command\":\"true\",\"timeout\":2147484}", ri_text::TIMEOUT_TOO_LARGE_ERROR),
        (
            "bash",
            "{\"command\":true}",
            "Validation failed for tool \"bash\":\n  - command: expected string, got boolean\n\nReceived arguments:\n{\n  \"command\": true\n}",
        ),
    ];
    for (tool, arguments, expected) in cases {
        let outcome = call(&context, tool, arguments)?;
        expect_outcome(format!("{tool} {arguments}").as_str(), &outcome, expected, true)?;
    }
    Ok(())
}

/// A missing working directory: Pi's text, before anything is spawned (also off Linux).
pub(crate) fn bash_missing_working_directory() -> Result<(), String> {
    let outcome = call(&nowhere(), "bash", "{\"command\":\"echo test\"}")?;
    expect_outcome(
        "missing cwd",
        &outcome,
        "Working directory does not exist: /nonexistent-ri-tools-check-dir\nCannot execute bash commands.",
        true,
    )
}

/// A shell that cannot be started is reported as Node reports it (`spawn <program> <CODE>`).
pub(crate) fn spawn_error_text() -> Result<(), String> {
    let error = ri_os::OsError::Spawn { program: "/nonexistent-shell".to_string(), errno: 2 };
    let text = crate::bash::spawn_error(&error);
    if text == "spawn /nonexistent-shell ENOENT" {
        Ok(())
    } else {
        Err(format!("got {text:?}"))
    }
}
