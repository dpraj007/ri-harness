//! Where a tool's `path` argument points, as Pi works it out.
//!
//! Ported from Pi's `packages/coding-agent/src/core/tools/path-utils.ts` and `src/utils/paths.ts`
//! (MIT, Copyright (c) 2026 Earendil Inc.), Linux rules:
//! - `~` is the home directory and `~/x` is `x` under it; a `file://` URL is its path
//!   (`fileURLToPath`); anything else is used as written. Relative paths resolve against the cwd and
//!   the result is normalised like Node's `path.resolve` (no `.`/`..`/empty segments, no trailing `/`).
//! - `read` and `edit` also try other spellings of the path (`readCandidates`), in this order: the
//!   path as written, then with ` AM.`/` PM.` given a narrow no-break space (macOS screenshot names),
//!   in NFD, with `'` as `’`, and NFD with `’`; then the same five for the path with its Unicode spaces
//!   as plain spaces. Spellings that land on the same place are dropped. A URL's spellings are written
//!   back as URLs.
//! - `write` uses only the path as written.

use crate::file_url::{FileUrl, encode_uri_component_keep_colon, file_url_to_path, parse_file_url};
use crate::nfd::nfd;

/// One spelling of a path, and the absolute place it names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathCandidate {
    /// The spelling, relative or absolute as given (or varied from what was given).
    pub spelling: String,
    pub absolute: String,
}

/// Pi's `normalizePath`: `~` and `~/` expansion with `home`, and `file://` URLs. `None` for `home`
/// leaves `~` alone.
pub fn expand_path(input: &str, home: Option<&str>) -> Result<String, String> {
    if let Some(home) = home {
        if input == "~" {
            return Ok(home.to_string());
        }
        if let Some(rest) = input.strip_prefix("~/") {
            return Ok(join(home, rest));
        }
    }
    if input.starts_with("file://") {
        return file_url_to_path(input);
    }
    Ok(input.to_string())
}

/// Pi's `resolveToCwd`: the absolute, normalised place `input` names when relative to `cwd`.
pub fn resolve_to_cwd(input: &str, cwd: &str, home: Option<&str>) -> Result<String, String> {
    let expanded = expand_path(input, home)?;
    if expanded.starts_with('/') {
        return Ok(normalize_absolute(expanded.as_str()));
    }
    let base = expand_path(cwd, home)?;
    let mut joined = String::with_capacity(base.len() + expanded.len() + 1);
    joined.push_str(base.as_str());
    joined.push('/');
    joined.push_str(expanded.as_str());
    Ok(normalize_absolute(joined.as_str()))
}

/// Pi's `readCandidates`: every spelling of `input` that names a different place, the path as
/// written first.
pub fn read_candidates(input: &str, cwd: &str, home: Option<&str>) -> Result<Vec<PathCandidate>, String> {
    let mut candidates: Vec<PathCandidate> = Vec::new();
    for spelling in spellings(input) {
        let absolute = resolve_to_cwd(spelling.as_str(), cwd, home)?;
        if !candidates.iter().any(|c: &PathCandidate| c.absolute == absolute) {
            candidates.push(PathCandidate { spelling, absolute });
        }
    }
    Ok(candidates)
}

/// Node's `path.dirname` of an absolute, normalised path.
pub fn dirname(path: &str) -> String {
    match path.rfind('/') {
        Some(0) | None => "/".to_string(),
        Some(at) => path.get(..at).unwrap_or("/").to_string(),
    }
}

/// Node's `path.join(home, rest)`: joined and normalised, keeping a trailing `/` of `rest`.
fn join(home: &str, rest: &str) -> String {
    if rest.is_empty() {
        return normalize(home, false);
    }
    let mut joined = String::with_capacity(home.len() + rest.len() + 1);
    joined.push_str(home);
    joined.push('/');
    joined.push_str(rest);
    normalize(joined.as_str(), rest.ends_with('/'))
}

/// `path.resolve` of an absolute path: normalised, without a trailing `/`.
fn normalize_absolute(path: &str) -> String {
    normalize(path, false)
}

/// Node's posix `path.normalize`: drops empty and `.` segments and resolves `..` (never above the
/// root of an absolute path).
fn normalize(path: &str, keep_trailing_slash: bool) -> String {
    let absolute = path.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for segment in path.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                if parts.last().is_some_and(|last: &&str| *last != "..") {
                    parts.pop();
                } else if !absolute {
                    parts.push("..");
                }
            }
            other => parts.push(other),
        }
    }
    let mut out = String::with_capacity(path.len());
    if absolute {
        out.push('/');
    }
    out.push_str(parts.join("/").as_str());
    if out.is_empty() {
        out.push('.');
    }
    if keep_trailing_slash && !out.ends_with('/') {
        out.push('/');
    }
    out
}

/// Pi's `spellings`: a URL and its varied forms, or the forms of a path.
fn spellings(input: &str) -> Vec<String> {
    if input.starts_with("file://") {
        let mut all = vec![input.to_string()];
        for form in url_forms(input) {
            if !all.contains(&form) {
                all.push(form);
            }
        }
        all
    } else {
        forms(input)
    }
}

/// Pi's `forms`: the variants of the path, then those of the path with Unicode spaces as spaces.
fn forms(path: &str) -> Vec<String> {
    let mut all = variants(path);
    all.extend(variants(unicode_spaces_to_space(path).as_str()));
    all
}

/// Pi's `variants`: as written, AM/PM with a narrow no-break space, NFD, `’` for `'`, both.
fn variants(path: &str) -> Vec<String> {
    let decomposed = nfd(path);
    vec![
        path.to_string(),
        narrow_space_before_am_pm(path),
        decomposed.clone(),
        path.replace('\'', "\u{2019}"),
        decomposed.replace('\'', "\u{2019}"),
    ]
}

/// `/[\u00A0\u2000-\u200A\u202F\u205F\u3000]/g` replaced by a space.
fn unicode_spaces_to_space(path: &str) -> String {
    path.chars()
        .map(|c: char| {
            let code = c as u32;
            let is_space = code == 0xA0 || (0x2000..=0x200A).contains(&code) || matches!(code, 0x202F | 0x205F | 0x3000);
            if is_space { ' ' } else { c }
        })
        .collect()
}

/// `path.replace(/ (AM|PM)\./gi, "\u202F$1.")`.
fn narrow_space_before_am_pm(path: &str) -> String {
    let bytes = path.as_bytes();
    let mut out = String::with_capacity(path.len() + 4);
    let mut index: usize = 0;
    while index < bytes.len() {
        let here: u8 = bytes.get(index).copied().unwrap_or(0);
        let after: u8 = bytes.get(index + 3).copied().unwrap_or(0);
        if here == b' '
            && after == b'.'
            && let Some(word) = path.get(index + 1..index + 3)
            && (word.eq_ignore_ascii_case("am") || word.eq_ignore_ascii_case("pm"))
        {
            out.push('\u{202F}');
            out.push_str(word);
            out.push('.');
            index += 4;
            continue;
        }
        // Copy one character (the pattern starts with ASCII, so a character boundary is safe).
        let next = next_boundary(path, index);
        out.push_str(path.get(index..next).unwrap_or(""));
        index = next;
    }
    out
}

fn next_boundary(text: &str, index: usize) -> usize {
    let mut next = index + 1;
    while next < text.len() && !text.is_char_boundary(next) {
        next += 1;
    }
    next
}

/// Pi's `urlForms`: the changed spellings of a file URL, each name of its decoded path varied and
/// written back percent-encoded. None for a URL that does not parse.
fn url_forms(href: &str) -> Vec<String> {
    let Ok(url) = parse_file_url(href) else {
        return Vec::new();
    };
    let Some(names) = decoded_name_forms(&url) else {
        return Vec::new();
    };
    let count = names.first().map(|forms: &Vec<String>| forms.len()).unwrap_or(0);
    let mut changed: Vec<String> = Vec::new();
    for form in 1..count {
        let unchanged = names.iter().all(|forms: &Vec<String>| {
            // Bound first: no generic call inside a comparison (dialect guide 3.1).
            let varied: Option<&String> = forms.get(form);
            let written: Option<&String> = forms.first();
            varied == written
        });
        if unchanged {
            continue;
        }
        let mut href = String::from("file://");
        for forms in &names {
            href.push('/');
            href.push_str(encode_uri_component_keep_colon(forms.get(form).map(|s: &String| s.as_str()).unwrap_or("")).as_str());
        }
        href.push_str(url.suffix.as_str());
        if !changed.contains(&href) {
            changed.push(href);
        }
    }
    changed
}

/// The forms of each decoded name of the URL's path. `None` if a name does not decode.
fn decoded_name_forms(url: &FileUrl) -> Option<Vec<Vec<String>>> {
    let mut names: Vec<Vec<String>> = Vec::new();
    for segment in &url.segments {
        let decoded = crate::file_url::decode_uri_component(segment.as_str()).ok()?;
        names.push(forms(decoded.as_str()));
    }
    Some(names)
}
