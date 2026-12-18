//! `file://` URLs as Node.js reads them: the WHATWG URL parser's rules for the `file` scheme, then
//! `fileURLToPath` (Linux rules). Only what a path argument needs: the host must be empty or
//! `localhost`, the query and fragment are dropped, and `.`/`..` segments are resolved as the URL
//! parser does. The error texts are Node's, because Pi passes them to the model.

/// Node's errors, by the step that fails.
pub const INVALID_URL: &str = "Invalid URL";
pub const HOST_ERROR: &str = "File URL host must be \"localhost\" or empty on linux";
pub const ENCODED_SLASH_ERROR: &str = "File URL path must not include encoded / characters";
pub const MALFORMED_ERROR: &str = "URI malformed";

/// A parsed `file:` URL: the path segments as the URL serialises them (percent-encoded), and the raw
/// query and fragment text (each with its `?` or `#`), kept only to rebuild the URL's spelling.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileUrl {
    pub segments: Vec<String>,
    pub suffix: String,
}

impl FileUrl {
    /// The URL's `pathname`: `/` followed by the segments joined with `/`.
    pub fn pathname(&self) -> String {
        let mut out = String::new();
        for segment in &self.segments {
            out.push('/');
            out.push_str(segment.as_str());
        }
        if out.is_empty() {
            out.push('/');
        }
        out
    }
}

/// `new URL(input)` for an input that starts with `file://`. Errors are Node's messages.
pub fn parse_file_url(input: &str) -> Result<FileUrl, String> {
    let cleaned = clean_input(input);
    let rest = match cleaned.strip_prefix("file://") {
        Some(rest) => rest,
        None => return Err(INVALID_URL.to_string()),
    };
    let host_end = rest.find(['/', '\\', '?', '#']).unwrap_or(rest.len());
    let host = rest.get(..host_end).unwrap_or("");
    let after_host = rest.get(host_end..).unwrap_or("");
    // A Windows drive letter where the host would be is the first path segment.
    let path_and_suffix = if is_windows_drive_letter(host) {
        rest
    } else {
        check_host(host)?;
        after_host.strip_prefix(['/', '\\']).unwrap_or(after_host)
    };
    let suffix_start = path_and_suffix.find(['?', '#']).unwrap_or(path_and_suffix.len());
    let path = path_and_suffix.get(..suffix_start).unwrap_or("");
    let suffix = path_and_suffix.get(suffix_start..).unwrap_or("");
    Ok(FileUrl { segments: parse_path(path), suffix: suffix.to_string() })
}

/// Node's `fileURLToPath` on Linux for an input that starts with `file://`.
pub fn file_url_to_path(input: &str) -> Result<String, String> {
    let url = parse_file_url(input)?;
    let pathname = url.pathname();
    if has_encoded_slash(pathname.as_str()) {
        return Err(ENCODED_SLASH_ERROR.to_string());
    }
    decode_uri_component(pathname.as_str())
}

/// The URL parser drops leading and trailing C0 controls and spaces, and every tab and newline.
fn clean_input(input: &str) -> String {
    let trimmed = input.trim_matches(|c: char| (c as u32) <= 0x20);
    trimmed.chars().filter(|c: &char| !matches!(c, '\t' | '\n' | '\r')).collect()
}

fn check_host(host: &str) -> Result<(), String> {
    if host.is_empty() {
        return Ok(());
    }
    let decoded = match percent_decode_bytes(host) {
        Some(bytes) => match String::from_utf8(bytes) {
            Ok(text) => text,
            Err(_) => return Err(INVALID_URL.to_string()),
        },
        None => return Err(INVALID_URL.to_string()),
    };
    if decoded.eq_ignore_ascii_case("localhost") {
        return Ok(());
    }
    if decoded.starts_with('[') && decoded.ends_with(']') {
        return Err(HOST_ERROR.to_string());
    }
    if decoded.chars().any(is_forbidden_domain_char) {
        return Err(INVALID_URL.to_string());
    }
    Err(HOST_ERROR.to_string())
}

fn is_forbidden_domain_char(c: char) -> bool {
    let code = c as u32;
    code <= 0x20
        || code == 0x7F
        || matches!(c, '#' | '%' | '/' | ':' | '<' | '>' | '?' | '@' | '[' | '\\' | ']' | '^' | '|')
}

/// `C:` or `C|`.
fn is_windows_drive_letter(text: &str) -> bool {
    let bytes = text.as_bytes();
    let first: u8 = bytes.first().copied().unwrap_or(0);
    let second: u8 = bytes.get(1).copied().unwrap_or(0);
    bytes.len() == 2 && first.is_ascii_alphabetic() && (second == b':' || second == b'|')
}

/// The URL parser's path state for a special scheme: segments split on `/` or `\`, percent-encoded,
/// with `.` and `..` resolved.
fn parse_path(path: &str) -> Vec<String> {
    let mut segments: Vec<String> = Vec::new();
    let pieces: Vec<&str> = path.split(['/', '\\']).collect();
    let last = pieces.len().saturating_sub(1);
    for (index, piece) in pieces.iter().enumerate() {
        let at_end = index == last;
        let buffer = encode_path_segment(piece);
        if is_double_dot(buffer.as_str()) {
            shorten(&mut segments);
            if at_end {
                segments.push(String::new());
            }
        } else if is_single_dot(buffer.as_str()) {
            if at_end {
                segments.push(String::new());
            }
        } else {
            let mut buffer = buffer;
            if segments.is_empty() && is_windows_drive_letter(buffer.as_str()) {
                buffer.truncate(1);
                buffer.push(':');
            }
            segments.push(buffer);
        }
    }
    segments
}

fn shorten(segments: &mut Vec<String>) {
    if segments.len() == 1 && segments.first().is_some_and(|s: &String| is_normalized_drive_letter(s.as_str())) {
        return;
    }
    segments.pop();
}

fn is_normalized_drive_letter(text: &str) -> bool {
    is_windows_drive_letter(text) && text.ends_with(':')
}

fn is_single_dot(segment: &str) -> bool {
    segment == "." || segment.eq_ignore_ascii_case("%2e")
}

fn is_double_dot(segment: &str) -> bool {
    matches!(segment, "..")
        || segment.eq_ignore_ascii_case(".%2e")
        || segment.eq_ignore_ascii_case("%2e.")
        || segment.eq_ignore_ascii_case("%2e%2e")
}

/// The path percent-encode set: C0 controls, space, `"`, `#`, `<`, `>`, `?`, `` ` ``, `{`, `}`, and
/// everything above `~`.
fn encode_path_segment(segment: &str) -> String {
    let mut out = String::with_capacity(segment.len());
    for c in segment.chars() {
        let code = c as u32;
        let encode = !(0x20..=0x7E).contains(&code)
            || matches!(c, ' ' | '"' | '#' | '<' | '>' | '?' | '`' | '{' | '}');
        if encode {
            push_percent_encoded(c, &mut out);
        } else {
            out.push(c);
        }
    }
    out
}

/// Each UTF-8 byte of `c` as `%XX` (upper-case hex).
pub fn push_percent_encoded(c: char, out: &mut String) {
    let mut buffer = [0u8; 4];
    for b in c.encode_utf8(&mut buffer).bytes() {
        out.push_str(&format!("%{b:02X}"));
    }
}

fn has_encoded_slash(pathname: &str) -> bool {
    let bytes = pathname.as_bytes();
    for (index, b) in bytes.iter().enumerate() {
        if *b != b'%' {
            continue;
        }
        let second: u8 = bytes.get(index + 1).copied().unwrap_or(0);
        let third: u8 = bytes.get(index + 2).copied().unwrap_or(0);
        if second == b'2' && (third | 0x20) == b'f' {
            return true;
        }
    }
    false
}

/// JavaScript's `decodeURIComponent`: every `%XX` decoded, and the result must be valid UTF-8.
pub fn decode_uri_component(text: &str) -> Result<String, String> {
    match percent_decode_bytes(text) {
        Some(bytes) => String::from_utf8(bytes).map_err(|_| MALFORMED_ERROR.to_string()),
        None => Err(MALFORMED_ERROR.to_string()),
    }
}

/// The bytes of `text` with each `%XX` decoded. `None` if a `%` is not followed by two hex digits.
fn percent_decode_bytes(text: &str) -> Option<Vec<u8>> {
    let bytes = text.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut index: usize = 0;
    while index < bytes.len() {
        let b = *bytes.get(index)?;
        if b != b'%' {
            out.push(b);
            index += 1;
            continue;
        }
        let high = hex_value(*bytes.get(index + 1)?)?;
        let low = hex_value(*bytes.get(index + 2)?)?;
        out.push(high * 16 + low);
        index += 3;
    }
    Some(out)
}

fn hex_value(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// JavaScript's `encodeURIComponent(name).replace(/%3A/gi, ":")`, as Pi writes a varied path name
/// back into a URL.
pub fn encode_uri_component_keep_colon(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for c in name.chars() {
        let keep = c.is_ascii_alphanumeric()
            || matches!(c, '-' | '_' | '.' | '!' | '~' | '*' | '\'' | '(' | ')' | ':');
        if keep {
            out.push(c);
        } else {
            push_percent_encoded(c, &mut out);
        }
    }
    out
}
