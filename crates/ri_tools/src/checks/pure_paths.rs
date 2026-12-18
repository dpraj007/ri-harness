//! Path handling without the file system: expansion, resolution, file URLs and spellings.
//! Expected values for file URLs and `path.resolve` were taken from Node 22 (`fileURLToPath`,
//! `path.resolve`, `path.join`).

use crate::file_url::{ENCODED_SLASH_ERROR, HOST_ERROR, INVALID_URL, MALFORMED_ERROR};
use crate::nfd::nfd;
use crate::paths::{PathCandidate, read_candidates, resolve_to_cwd};

const CWD: &str = "/work/dir";
const HOME: &str = "/home/u";

/// `(input, with home?, expected absolute path or error)`.
const RESOLVE_TABLE: &[(&str, bool, Result<&str, &str>)] = &[
    ("~", true, Ok("/home/u")),
    ("~/", true, Ok("/home/u")),
    ("~/notes.txt", true, Ok("/home/u/notes.txt")),
    ("~/a/../b//c/", true, Ok("/home/u/b/c")),
    ("~x", true, Ok("/work/dir/~x")),
    ("~/notes.txt", false, Ok("/work/dir/~/notes.txt")),
    ("notes.txt", true, Ok("/work/dir/notes.txt")),
    ("./a/../b/", true, Ok("/work/dir/b")),
    ("../up.txt", true, Ok("/work/up.txt")),
    ("../../../../x", true, Ok("/x")),
    ("", true, Ok("/work/dir")),
    ("/abs//p/./q/", true, Ok("/abs/p/q")),
    ("/", true, Ok("/")),
    ("file:///tmp/a%20b", true, Ok("/tmp/a b")),
    ("file://localhost/x", true, Ok("/x")),
    ("file://LOCALHOST/x", true, Ok("/x")),
    ("file://host/x", true, Err(HOST_ERROR)),
    ("file://[::1]/x", true, Err(HOST_ERROR)),
    ("file://ex ample/x", true, Err(INVALID_URL)),
    ("file:///a/%2F", true, Err(ENCODED_SLASH_ERROR)),
    ("file:///a/%2f/b", true, Err(ENCODED_SLASH_ERROR)),
    ("file:///a/%zz", true, Err(MALFORMED_ERROR)),
    ("file:///a/%FF", true, Err(MALFORMED_ERROR)),
    ("file:///a%", true, Err(MALFORMED_ERROR)),
    ("file:///a/../b", true, Ok("/b")),
    ("file:///a/./b/..", true, Ok("/a")),
    ("file:///a/%2e%2E/c", true, Ok("/c")),
    ("file:///a/.%2e", true, Ok("/")),
    ("file:///a\\b", true, Ok("/a/b")),
    ("file:///a/b%5Cc", true, Ok("/a/b\\c")),
    ("file:///a?q#f", true, Ok("/a")),
    ("file:///a\tb\nc", true, Ok("/abc")),
    ("file:///a b", true, Ok("/a b")),
    ("file://", true, Ok("/")),
    ("file:///", true, Ok("/")),
    ("file:////x", true, Ok("/x")),
    ("file:///C:/x", true, Ok("/C:/x")),
    ("file:///C|/x", true, Ok("/C:/x")),
    ("file:///caf\u{e9}", true, Ok("/caf\u{e9}")),
    ("file:///caf%C3%A9", true, Ok("/caf\u{e9}")),
    // Not a URL to Pi: the test is on the text as written.
    (" file:///x", true, Ok("/work/dir/ file:/x")),
    ("FILE:///x", true, Ok("/work/dir/FILE:/x")),
];

pub(crate) fn path_resolution_table() -> Result<(), String> {
    for (input, with_home, expected) in RESOLVE_TABLE {
        let home = if *with_home { Some(HOME) } else { None };
        let actual = resolve_to_cwd(input, CWD, home);
        let matches = match (&actual, expected) {
            (Ok(path), Ok(want)) => path.as_str() == *want,
            (Err(message), Err(want)) => message.as_str() == *want,
            _ => false,
        };
        if !matches {
            return Err(format!("{input:?} (home: {with_home}): expected {expected:?}, got {actual:?}"));
        }
    }
    Ok(())
}

fn candidate(spelling: &str, absolute: &str) -> PathCandidate {
    PathCandidate { spelling: spelling.to_string(), absolute: absolute.to_string() }
}

fn expect_candidates(input: &str, expected: Vec<PathCandidate>) -> Result<(), String> {
    let actual = read_candidates(input, CWD, Some(HOME))?;
    if actual == expected {
        Ok(())
    } else {
        Err(format!("{input:?}: expected {expected:?}, got {actual:?}"))
    }
}

/// Pi's `readCandidates`: the spellings tried, in order, without duplicates.
pub(crate) fn path_spellings() -> Result<(), String> {
    expect_candidates("a.txt", vec![candidate("a.txt", "/work/dir/a.txt")])?;
    expect_candidates("/abs/a.txt", vec![candidate("/abs/a.txt", "/abs/a.txt")])?;
    expect_candidates(
        "Shot 10.00 AM.png",
        vec![
            candidate("Shot 10.00 AM.png", "/work/dir/Shot 10.00 AM.png"),
            candidate("Shot 10.00\u{202F}AM.png", "/work/dir/Shot 10.00\u{202F}AM.png"),
        ],
    )?;
    expect_candidates(
        "Shot 10.00\u{202F}pm.png",
        vec![
            candidate("Shot 10.00\u{202F}pm.png", "/work/dir/Shot 10.00\u{202F}pm.png"),
            candidate("Shot 10.00 pm.png", "/work/dir/Shot 10.00 pm.png"),
        ],
    )?;
    expect_candidates(
        "\u{4F1A}\u{8B70}\u{3000}\u{30E1}\u{30E2}.md",
        vec![
            candidate("\u{4F1A}\u{8B70}\u{3000}\u{30E1}\u{30E2}.md", "/work/dir/\u{4F1A}\u{8B70}\u{3000}\u{30E1}\u{30E2}.md"),
            candidate("\u{4F1A}\u{8B70} \u{30E1}\u{30E2}.md", "/work/dir/\u{4F1A}\u{8B70} \u{30E1}\u{30E2}.md"),
        ],
    )?;
    expect_candidates(
        "it's caf\u{e9}.txt",
        vec![
            candidate("it's caf\u{e9}.txt", "/work/dir/it's caf\u{e9}.txt"),
            candidate("it's cafe\u{301}.txt", "/work/dir/it's cafe\u{301}.txt"),
            candidate("it\u{2019}s caf\u{e9}.txt", "/work/dir/it\u{2019}s caf\u{e9}.txt"),
            candidate("it\u{2019}s cafe\u{301}.txt", "/work/dir/it\u{2019}s cafe\u{301}.txt"),
        ],
    )?;
    expect_candidates(
        "file:///tmp/10 AM.txt",
        vec![
            candidate("file:///tmp/10 AM.txt", "/tmp/10 AM.txt"),
            candidate("file:///tmp/10%E2%80%AFAM.txt", "/tmp/10\u{202F}AM.txt"),
        ],
    )?;
    expect_candidates(
        "file:///tmp/my%C2%A0notes.md?x",
        vec![
            candidate("file:///tmp/my%C2%A0notes.md?x", "/tmp/my\u{A0}notes.md"),
            candidate("file:///tmp/my%20notes.md?x", "/tmp/my notes.md"),
        ],
    )?;
    // A malformed URL has no other spellings; resolving it reports the error.
    match read_candidates("file:///a/%zz", CWD, Some(HOME)) {
        Err(message) if message == MALFORMED_ERROR => Ok(()),
        other => Err(format!("malformed URL: expected {MALFORMED_ERROR:?}, got {other:?}")),
    }
}

/// `normalize("NFD")`, against values from Node 22.
pub(crate) fn nfd_matches_javascript() -> Result<(), String> {
    let cases: &[(&str, &str)] = &[
        ("plain ascii", "plain ascii"),
        ("caf\u{e9} \u{FB01} \u{AC00}", "cafe\u{301} \u{FB01} \u{1100}\u{1161}"),
        ("\u{AC01}", "\u{1100}\u{1161}\u{11A8}"),
        ("\u{1EC7}", "e\u{323}\u{302}"),
        ("a\u{302}\u{323}", "a\u{323}\u{302}"),
        ("\u{212B}", "A\u{30A}"),
        ("\u{3000}", "\u{3000}"),
        ("\u{1D15E}", "\u{1D157}\u{1D165}"),
    ];
    for (input, expected) in cases {
        let actual = nfd(input);
        if actual.as_str() != *expected {
            return Err(format!("nfd({input:?}): expected {expected:?}, got {actual:?}"));
        }
    }
    Ok(())
}
