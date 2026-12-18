//! The `edit` tool on real files: ports of Pi's edit cases in `tools.test.ts`, including the CRLF/BOM
//! round trips and the Unicode-space spellings (MIT, Copyright (c) 2026 Earendil Inc.). Linux only.

use ri_json::Json;

use crate::checks::support::{
    TempDir, bypasses_permissions, expect_contains, expect_file, expect_outcome, json, make_dir, object, put, quote,
    sh, with_temp_dir,
};
use crate::run_tool;

/// Runs `edit` on `path` with `edits` given as JSON text.
fn edit(dir: &TempDir, path: &str, edits: &str) -> Result<crate::ToolOutcome, String> {
    let arguments = object(&[("path", Json::string(path)), ("edits", json(edits)?)]);
    Ok(run_tool(&dir.context(), "edit", &arguments))
}

pub(crate) fn edit_replaces_and_fails_like_pi() -> Result<(), String> {
    with_temp_dir("edit-basic", |dir: &TempDir| {
        let file = dir.join("edit-test.txt");
        put(file.as_str(), b"Hello, world!")?;
        let outcome = edit(dir, file.as_str(), r#"[{"oldText":"world","newText":"testing"}]"#)?;
        expect_outcome("replace", &outcome, format!("Successfully replaced 1 block(s) in {file}.").as_str(), false)?;
        expect_file(file.as_str(), b"Hello, testing!")?;
        let outcome = edit(dir, file.as_str(), r#"[{"oldText":"nonexistent","newText":"x"}]"#)?;
        let text = format!(
            "Could not find the exact text in {file}. The old text must match exactly including all whitespace and newlines."
        );
        expect_outcome("not found", &outcome, text.as_str(), true)?;
        expect_file(file.as_str(), b"Hello, testing!")?;
        let missing = dir.join("missing.txt");
        let outcome = edit(dir, missing.as_str(), r#"[{"oldText":"hello","newText":"world"}]"#)?;
        expect_outcome("missing", &outcome, format!("Could not edit file: {missing}. Error code: ENOENT.").as_str(), true)?;
        put(dir.join("foo.txt").as_str(), b"foo foo foo")?;
        let outcome = edit(dir, "foo.txt", r#"[{"oldText":"foo","newText":"bar"}]"#)?;
        expect_contains("duplicates", &outcome, "Found 3 occurrences of the text in foo.txt.", true)?;
        put(dir.join("multi.txt").as_str(), b"alpha\nbeta\ngamma\ndelta\n")?;
        let edits = r#"[{"oldText":"alpha\n","newText":"ALPHA\n"},{"oldText":"gamma\n","newText":"GAMMA\n"}]"#;
        expect_outcome("multi", &edit(dir, "multi.txt", edits)?, "Successfully replaced 2 block(s) in multi.txt.", false)?;
        expect_file(dir.join("multi.txt").as_str(), b"ALPHA\nbeta\nGAMMA\ndelta\n")?;
        put(dir.join("orig.txt").as_str(), b"foo\nbar\nbaz\n")?;
        let edits = r#"[{"oldText":"foo\n","newText":"foo bar\n"},{"oldText":"bar\n","newText":"BAR\n"}]"#;
        expect_contains("not incremental", &edit(dir, "orig.txt", edits)?, "Successfully replaced 2", false)?;
        expect_file(dir.join("orig.txt").as_str(), b"foo bar\nBAR\nbaz\n")?;
        put(dir.join("overlap.txt").as_str(), b"one\ntwo\nthree\n")?;
        let edits = r#"[{"oldText":"one\ntwo\n","newText":"ONE\nTWO\n"},{"oldText":"two\nthree\n","newText":"TWO\nTHREE\n"}]"#;
        expect_contains("overlap", &edit(dir, "overlap.txt", edits)?, "overlap in overlap.txt", true)?;
        expect_file(dir.join("overlap.txt").as_str(), b"one\ntwo\nthree\n")?;
        put(dir.join("partial.txt").as_str(), b"alpha\nbeta\ngamma\n")?;
        let edits = r#"[{"oldText":"alpha\n","newText":"ALPHA\n"},{"oldText":"missing\n","newText":"MISSING\n"}]"#;
        expect_contains("no partial apply", &edit(dir, "partial.txt", edits)?, "Could not find edits[1] in partial.txt", true)?;
        expect_file(dir.join("partial.txt").as_str(), b"alpha\nbeta\ngamma\n")
    })
}

/// `edits` as a JSON string, as one object, and the legacy top-level `oldText`/`newText`.
pub(crate) fn edit_argument_forms() -> Result<(), String> {
    with_temp_dir("edit-forms", |dir: &TempDir| {
        put(dir.join("f.txt").as_str(), b"a b c d")?;
        let forms = [
            r#"{"path":"f.txt","edits":"[{\"oldText\":\"a\",\"newText\":\"A\"}]"}"#,
            r#"{"path":"f.txt","edits":"{\"oldText\":\"b\",\"newText\":\"B\"}"}"#,
            r#"{"path":"f.txt","edits":{"oldText":"c","newText":"C"}}"#,
            r#"{"path":"f.txt","oldText":"d","newText":"D"}"#,
        ];
        for arguments in forms {
            let outcome = run_tool(&dir.context(), "edit", &json(arguments)?);
            expect_outcome(arguments, &outcome, "Successfully replaced 1 block(s) in f.txt.", false)?;
        }
        let both = r#"{"path":"f.txt","edits":[{"oldText":"A","newText":"1"}],"oldText":"B","newText":"2"}"#;
        let outcome = run_tool(&dir.context(), "edit", &json(both)?);
        expect_outcome("edits plus legacy", &outcome, "Successfully replaced 2 block(s) in f.txt.", false)?;
        expect_file(dir.join("f.txt").as_str(), b"1 2 C D")
    })
}

/// Line endings and the byte order mark survive on disk.
pub(crate) fn edit_crlf_and_bom_on_disk() -> Result<(), String> {
    with_temp_dir("edit-crlf", |dir: &TempDir| {
        let cases: &[(&[u8], &str, &[u8])] = &[
            (b"first\r\nsecond\r\nthird\r\n", r#"[{"oldText":"second\n","newText":"REPLACED\n"}]"#, b"first\r\nREPLACED\r\nthird\r\n"),
            (b"first\nsecond\nthird\n", r#"[{"oldText":"second\n","newText":"REPLACED\n"}]"#, b"first\nREPLACED\nthird\n"),
            (
                "\u{FEFF}first\r\nsecond\r\nthird\r\n".as_bytes(),
                r#"[{"oldText":"second\n","newText":"REPLACED\n"}]"#,
                "\u{FEFF}first\r\nREPLACED\r\nthird\r\n".as_bytes(),
            ),
            (
                "\u{FEFF}first\r\nsecond\r\nthird\r\nfourth\r\n".as_bytes(),
                r#"[{"oldText":"second\n","newText":"SECOND\n"},{"oldText":"fourth\n","newText":"FOURTH\n"}]"#,
                "\u{FEFF}first\r\nSECOND\r\nthird\r\nFOURTH\r\n".as_bytes(),
            ),
            (b"first\r\nsecond\r\nthird", r#"[{"oldText":"second\nthird","newText":"2a\r\n2b\nthird!"}]"#, b"first\r\n2a\r\n2b\r\nthird!"),
        ];
        for (index, (before, edits, after)) in cases.iter().enumerate() {
            let name = format!("case{index}.txt");
            put(dir.join(name.as_str()).as_str(), before)?;
            expect_contains(name.as_str(), &edit(dir, name.as_str(), edits)?, "Successfully replaced", false)?;
            expect_file(dir.join(name.as_str()).as_str(), after)?;
        }
        put(dir.join("mixed.txt").as_str(), b"hello\r\nworld\r\n---\r\nhello\nworld\n")?;
        let outcome = edit(dir, "mixed.txt", r#"[{"oldText":"hello\nworld\n","newText":"replaced\n"}]"#)?;
        expect_contains("duplicates across endings", &outcome, "Found 2 occurrences", true)?;
        expect_file(dir.join("mixed.txt").as_str(), b"hello\r\nworld\r\n---\r\nhello\nworld\n")
    })
}

pub(crate) fn edit_errors_follow_node() -> Result<(), String> {
    with_temp_dir("edit-errors", |dir: &TempDir| {
        make_dir(dir.join("folder").as_str())?;
        let outcome = edit(dir, "folder", r#"[{"oldText":"a","newText":"b"}]"#)?;
        expect_outcome("directory", &outcome, "EISDIR: illegal operation on a directory, read", true)?;
        put(dir.join("plain").as_str(), b"x")?;
        let outcome = edit(dir, "plain/sub.txt", r#"[{"oldText":"a","newText":"b"}]"#)?;
        expect_outcome("under a file", &outcome, "Could not edit file: plain/sub.txt. Error code: ENOTDIR.", true)?;
        let file = dir.join("edit-readonly.txt");
        put(file.as_str(), b"hello\n")?;
        let privileged = bypasses_permissions(dir)?;
        sh(format!("chmod 444 {}", quote(file.as_str())).as_str())?;
        let outcome = edit(dir, file.as_str(), r#"[{"oldText":"hello","newText":"world"}]"#)?;
        if privileged {
            expect_contains("read-only, privileged", &outcome, "Successfully replaced 1 block(s)", false)?;
            expect_file(file.as_str(), b"world\n")
        } else {
            expect_outcome("read-only", &outcome, format!("Could not edit file: {file}. Error code: EACCES.").as_str(), true)?;
            expect_file(file.as_str(), b"hello\n")
        }
    })
}

/// Pi's "tool paths with Unicode spaces" cases for edit.
pub(crate) fn edit_spellings() -> Result<(), String> {
    with_temp_dir("edit-spellings", |dir: &TempDir| {
        let cjk = "\u{4F1A}\u{8B70}\u{3000}\u{30E1}\u{30E2}.md";
        let sibling = "\u{4F1A}\u{8B70} \u{30E1}\u{30E2}.md";
        put(dir.join(cjk).as_str(), b"before: real")?;
        put(dir.join(sibling).as_str(), b"before: sibling")?;
        let outcome = edit(dir, cjk, r#"[{"oldText":"before","newText":"after"}]"#)?;
        expect_outcome("U+3000", &outcome, format!("Successfully replaced 1 block(s) in {cjk}.").as_str(), false)?;
        expect_file(dir.join(cjk).as_str(), b"after: real")?;
        expect_file(dir.join(sibling).as_str(), b"before: sibling")?;
        let screenshot = "Shot 10.00\u{202F}AM.txt";
        put(dir.join(screenshot).as_str(), b"before: shot")?;
        let outcome = edit(dir, "Shot 10.00 AM.txt", r#"[{"oldText":"before","newText":"after"}]"#)?;
        let text = format!("Successfully replaced 1 block(s) in {screenshot}.");
        expect_outcome("screenshot typed plainly", &outcome, text.as_str(), false)?;
        expect_file(dir.join(screenshot).as_str(), b"after: shot")?;
        // ENOTDIR on the spelling as written stops the lookup: the plain-space file is not touched.
        put(dir.join("my\u{3000}dir").as_str(), b"a file")?;
        make_dir(dir.join("my dir").as_str())?;
        put(dir.join("my dir/file.md").as_str(), b"before")?;
        let outcome = edit(dir, "my\u{3000}dir/file.md", r#"[{"oldText":"before","newText":"after"}]"#)?;
        let text = "Could not edit file: my\u{3000}dir/file.md. Error code: ENOTDIR.";
        expect_outcome("ENOTDIR wins", &outcome, text, true)?;
        expect_file(dir.join("my dir/file.md").as_str(), b"before")?;
        // A missing path with several spellings: the first lstat's code, on the path as written.
        let outcome = edit(dir, "it's.txt", r#"[{"oldText":"a","newText":"b"}]"#)?;
        expect_outcome("missing, several spellings", &outcome, "Could not edit file: it's.txt. Error code: ENOENT.", true)
    })
}
