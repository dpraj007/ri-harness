//! Checks for the bash tool's text, ported from Pi's `test/tools.test.ts` ("bash tool"),
//! `test/output-file-failures.test.ts` and `test/suite/regressions/11613-bash-timeout-after-shell-exit.test.ts`.

use crate::bash_text::{
    BashEnd, FullOutputFile, INVALID_TIMEOUT_ERROR, ShellExit, TIMEOUT_TOO_LARGE_ERROR,
    bash_output, bash_output_for_bytes, timeout_millis, working_directory_missing,
};
use crate::checks::bash_rows::ROWS;
use crate::checks::util::{fnv1a64, same_bool, same_text};
use crate::output_tail::OutputTail;

const SAVED_PATH: &str = "/tmp/pi-bash-0123456789abcdef.log";
const FAILED_ERROR: &str = "ENOSPC: no space left on device, write";

/// The inputs of one reference case.
pub struct BashCase {
    pub chunks: Vec<Vec<u8>>,
    pub file: Option<FullOutputFile>,
    pub end: BashEnd,
}

fn split_chunks(bytes: &[u8], size: usize) -> Vec<Vec<u8>> {
    let mut chunks: Vec<Vec<u8>> = Vec::new();
    let mut start: usize = 0;
    while start < bytes.len() {
        let end = start.saturating_add(size).min(bytes.len());
        chunks.push(bytes.get(start..end).unwrap_or(&[]).to_vec());
        start = end;
    }
    chunks
}

fn each_line(count: usize, make: &dyn Fn(usize) -> String) -> Vec<Vec<u8>> {
    let mut chunks: Vec<Vec<u8>> = Vec::new();
    for i in 1..=count {
        chunks.push(make(i).into_bytes());
    }
    chunks
}

fn one(text: &str) -> Vec<Vec<u8>> {
    vec![text.as_bytes().to_vec()]
}

fn timed_out(seconds: &str, shell_exit: Option<ShellExit>) -> BashEnd {
    BashEnd::TimedOut {
        seconds: seconds.to_string(),
        shell_exit,
    }
}

fn long_line_then(eol: &str, length: usize, blank: bool) -> Vec<Vec<u8>> {
    let mut text = format!("first line{eol}{}END{eol}", "y".repeat(length));
    if blank {
        text.push_str(eol);
    }
    split_chunks(text.as_bytes(), 8192)
}

fn chunks_for(case: usize) -> Vec<Vec<u8>> {
    let numbers = |i: usize| format!("{i}\n");
    match case {
        0 => one("out\n"),
        1 => one("fine\n"),
        4 => one("partial\n"),
        6 => one("started\n"),
        7 => vec![b"tick\n".to_vec(), b"boom\n".to_vec()],
        8 | 9 | 21 => each_line(3000, &numbers),
        10 => each_line(4000, &|i: usize| format!("line-{i:04}\n")),
        11 => long_line_then("\n", 219_000, false),
        12 => long_line_then("\n", 60_000, true),
        13 => long_line_then("\n", 219_000, true),
        14 => long_line_then("\r\n", 219_000, true),
        15 => vec![vec![0xe2], vec![0x82, 0xac, 0x0a]],
        16 => {
            let mut all = String::new();
            for i in 1..=300_000 {
                all.push_str(numbers(i).as_str());
            }
            split_chunks(all.as_bytes(), 65_536)
        }
        17 => one(format!("{}\n", "x".repeat(100)).repeat(1000).as_str()),
        18 => one("q".repeat(102_400).as_str()),
        19 => split_chunks(b"\xef\xbb\xbfhi\n", 1),
        20 => vec![
            vec![0xef],
            vec![0xbb],
            vec![0xbf, 0x61, 0xff, 0x0a, 0xe2, 0x82],
        ],
        22 => one("\n".repeat(300_000).as_str()),
        23 => split_chunks(
            format!("{}\n\u{a0}", "y".repeat(300_000)).as_bytes(),
            65_536,
        ),
        24 => split_chunks(
            format!("{}\n\u{85}", "y".repeat(300_000)).as_bytes(),
            65_536,
        ),
        25 => split_chunks(
            format!("{}\n\u{feff}", "y".repeat(300_000)).as_bytes(),
            65_536,
        ),
        26 => one("before-kill\n"),
        27 => one("x"),
        33 => one("a"),
        28 => one("\u{20ac}".repeat(30_000).as_str()),
        29 => {
            let text = format!(
                "{}{}\nabc",
                format!("{}\n", "z".repeat(99)).repeat(1500),
                "w".repeat(300_000)
            );
            split_chunks(text.as_bytes(), 4096)
        }
        30 => each_line(300, &|_i: usize| format!("{}\n", "x".repeat(1023))),
        31 => one(format!("{}\n", "\u{1F600}".repeat(20_000)).as_str()),
        _ => Vec::new(),
    }
}

fn end_for(case: usize) -> BashEnd {
    match case {
        0 => BashEnd::Exited(3),
        3 => BashEnd::Exited(1),
        4 => BashEnd::NoExitCode,
        5 | 9 => BashEnd::Aborted,
        6 => timed_out("0.3", None),
        7 => timed_out(
            "1",
            Some(ShellExit {
                exit_code: 3,
                after_millis: 250,
            }),
        ),
        8 => timed_out("5", None),
        26 => BashEnd::Exited(137),
        27 => BashEnd::Exited(-1),
        32 => timed_out(
            "2",
            Some(ShellExit {
                exit_code: 0,
                after_millis: 1950,
            }),
        ),
        33 => timed_out(
            "10",
            Some(ShellExit {
                exit_code: 1,
                after_millis: 2000,
            }),
        ),
        _ => BashEnd::Exited(0),
    }
}

/// The inputs `gen_bash.js` used for case `case`.
pub fn bash_case(case: usize) -> BashCase {
    let file = match case {
        16 => Some(FullOutputFile::Failed(FAILED_ERROR.to_string())),
        21 => None,
        _ => Some(FullOutputFile::Saved(SAVED_PATH.to_string())),
    };
    BashCase {
        chunks: chunks_for(case),
        file,
        end: end_for(case),
    }
}

pub fn check_bash_matches_pi_reference() -> Result<(), String> {
    for row in ROWS {
        let case = bash_case(row.case);
        let mut tail = OutputTail::default();
        for chunk in &case.chunks {
            tail.push(chunk.as_slice())?;
        }
        tail.finish();
        let result = bash_output(&tail, case.file.as_ref(), &case.end);
        let label = format!("case {}", row.case);
        if !row.text.is_empty() {
            same_text(&label, row.text, result.text.as_str())?;
        }
        same_bool(&format!("{label} isError"), row.is_error, result.is_error)?;
        if result.text.len() != row.bytes || fnv1a64(result.text.as_str()) != row.hash {
            let start = result.text.len().saturating_sub(200);
            let mut cut = start;
            while !result.text.is_char_boundary(cut) {
                cut += 1;
            }
            return Err(format!(
                "{label}: expected {} bytes hash 0x{:016x}, actual {} bytes hash 0x{:016x}, ending \"{}\"",
                row.bytes,
                row.hash,
                result.text.len(),
                fnv1a64(result.text.as_str()),
                crate::checks::util::escape(result.text.get(cut..).unwrap_or("")),
            ));
        }
    }
    Ok(())
}

pub fn check_bash_exit_code_text() -> Result<(), String> {
    // "should report non-zero exit codes as error results with structured content"
    let saved = FullOutputFile::Saved(SAVED_PATH.to_string());
    let result = bash_output_for_bytes(b"out\n", Some(&saved), &BashEnd::Exited(3));
    same_text(
        "echo out; exit 3",
        "out\n\n\nCommand exited with code 3",
        result.text.as_str(),
    )?;
    same_bool("exit 3 isError", true, result.is_error)?;
    let result = bash_output_for_bytes(b"", Some(&saved), &BashEnd::Exited(0));
    same_text("true", "(no output)", result.text.as_str())?;
    same_bool("true isError", false, result.is_error)
}

pub fn check_bash_errors_keep_only_their_message() -> Result<(), String> {
    let failed = BashEnd::Failed(working_directory_missing(
        "/this/directory/definitely/does/not/exist/12345",
    ));
    let result = bash_output_for_bytes(b"ignored output\n", None, &failed);
    same_text(
        "missing cwd",
        "Working directory does not exist: /this/directory/definitely/does/not/exist/12345\nCannot execute bash commands.",
        result.text.as_str(),
    )?;
    same_bool("missing cwd isError", true, result.is_error)
}

pub fn check_bash_timeout_argument() -> Result<(), String> {
    let cases: &[(f64, &str)] = &[
        (0.0, INVALID_TIMEOUT_ERROR),
        (-1.0, INVALID_TIMEOUT_ERROR),
        (f64::NAN, INVALID_TIMEOUT_ERROR),
        (f64::INFINITY, INVALID_TIMEOUT_ERROR),
        (2_147_483.648, TIMEOUT_TOO_LARGE_ERROR),
        (2_147_483.647, ""),
        (0.05, ""),
    ];
    for (seconds, expected) in cases {
        let actual = match timeout_millis(*seconds) {
            Ok(_) => String::new(),
            Err(message) => message,
        };
        same_text(&format!("timeout {seconds}"), expected, actual.as_str())?;
    }
    same_text(
        "max message",
        "Invalid timeout: maximum is 2147483.647 seconds",
        TIMEOUT_TOO_LARGE_ERROR,
    )?;
    let millis = timeout_millis(5.0).unwrap_or(-1.0);
    if millis == 5000.0 {
        Ok(())
    } else {
        Err(format!("timeout 5: expected 5000 ms, actual {millis}"))
    }
}

pub fn check_output_tail_counts_and_finish() -> Result<(), String> {
    let mut tail = OutputTail::default();
    tail.push(b"a\nb")?;
    tail.finish();
    let snapshot = tail.snapshot();
    same_text("content", "a\nb", snapshot.content.as_str())?;
    crate::checks::util::same_usize("total lines", 2, snapshot.total_lines)?;
    crate::checks::util::same_usize("last line bytes", 1, tail.last_line_bytes())?;
    match tail.push(b"more") {
        Err(message) => same_text(
            "push after finish",
            "Cannot append to a finished output accumulator",
            message.as_str(),
        ),
        Ok(()) => Err("push after finish: expected an error".to_string()),
    }?;
    // Pi starts its temp file on raw bytes too: a byte order mark makes 51203 raw bytes from 51200
    // decoded ones, so a file is needed although nothing is truncated.
    let mut tail = OutputTail::default();
    let mut data: Vec<u8> = vec![0xef, 0xbb, 0xbf];
    data.extend_from_slice("z".repeat(51_200).as_bytes());
    tail.push(data.as_slice())?;
    tail.finish();
    same_bool("needs file", true, tail.needs_full_output_file())?;
    same_bool("truncated", false, tail.snapshot().truncated)?;
    let mut tail = OutputTail::default();
    tail.push("z".repeat(51_200).as_bytes())?;
    same_bool("needs file at limit", false, tail.needs_full_output_file())
}
