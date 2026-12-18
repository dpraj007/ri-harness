//! `http://` and `https://` URLs, as used for provider base URLs.
//!
//! Deliberately narrower than the WHATWG URL standard: anything ambiguous is rejected rather than
//! guessed at. Rejected: other schemes, user information, empty hosts, ports outside 1-65535,
//! whitespace, control and non-ASCII characters (percent-encode them), backslashes, and numeric
//! hosts that are not a plain dotted-quad IPv4 address. Error messages never quote the URL, since
//! query strings may carry API keys.

mod host;

use crate::error::Error;

/// Longest URL accepted.
pub const MAX_URL_BYTES: usize = 8192;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scheme {
    Http,
    Https,
}

impl Scheme {
    pub fn default_port(self) -> u16 {
        match self {
            Scheme::Http => 80,
            Scheme::Https => 443,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Scheme::Http => "http",
            Scheme::Https => "https",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostKind {
    /// A DNS name, lower-cased.
    Name,
    /// A dotted-quad IPv4 literal.
    Ipv4,
    /// An IPv6 literal (written in brackets in the URL; stored without them).
    Ipv6,
}

/// A parsed URL. The fragment, if any, is dropped: it is never sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Url {
    pub scheme: Scheme,
    /// Lower-cased; an IPv6 literal without its brackets.
    pub host: String,
    pub host_kind: HostKind,
    /// The explicit port, or the scheme's default.
    pub port: u16,
    /// Path and query, always starting with '/'. This is the request target.
    pub path: String,
}

fn invalid(reason: &'static str) -> Error {
    Error::InvalidUrl { reason }
}

impl Url {
    pub fn parse(text: &str) -> Result<Url, Error> {
        check_characters(text)?;
        let (scheme, rest) = split_scheme(text)?;
        let rest_bytes = rest.as_bytes();
        let mut authority_end = rest_bytes.len();
        for (index, b) in rest_bytes.iter().enumerate() {
            if *b == b'/' || *b == b'?' || *b == b'#' {
                authority_end = index;
                break;
            }
        }
        let authority = rest.get(..authority_end).unwrap_or("");
        let tail = rest.get(authority_end..).unwrap_or("");
        let parts = split_authority(authority)?;
        let (host, host_kind) = host::parse_host(parts.host, parts.bracketed)?;
        let port = match parts.port {
            Some(port) => parse_port(port)?,
            None => scheme.default_port(),
        };
        Ok(Url {
            scheme,
            host,
            host_kind,
            port,
            path: path_and_query(tail),
        })
    }

    pub fn is_tls(&self) -> bool {
        self.scheme == Scheme::Https
    }

    /// `host:port`, with brackets around an IPv6 host: what a TCP connect or a TLS name needs.
    pub fn authority(&self) -> String {
        format!("{}:{}", self.bracketed_host(), self.port)
    }

    /// The value for the `host` request header: the port is left out when it is the default.
    pub fn host_header(&self) -> String {
        if self.port == self.scheme.default_port() {
            self.bracketed_host()
        } else {
            self.authority()
        }
    }

    fn bracketed_host(&self) -> String {
        match self.host_kind {
            HostKind::Ipv6 => format!("[{}]", self.host),
            HostKind::Name | HostKind::Ipv4 => self.host.clone(),
        }
    }
}

fn check_characters(text: &str) -> Result<(), Error> {
    if text.is_empty() {
        return Err(invalid("URL is empty"));
    }
    if text.len() > MAX_URL_BYTES {
        return Err(invalid("URL is longer than 8192 bytes"));
    }
    for b in text.as_bytes() {
        let b = *b;
        if b <= 0x20 || b == 0x7f {
            return Err(invalid("URL contains whitespace or a control character"));
        }
        if b >= 0x80 {
            return Err(invalid(
                "URL contains non-ASCII characters; percent-encode them",
            ));
        }
        if b == b'\\' {
            return Err(invalid("URL contains a backslash"));
        }
    }
    Ok(())
}

/// The rest of `text` after `prefix`, compared case-insensitively.
fn strip_prefix_ignore_case<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let head = text.get(..prefix.len())?;
    if head.eq_ignore_ascii_case(prefix) {
        text.get(prefix.len()..)
    } else {
        None
    }
}

fn split_scheme(text: &str) -> Result<(Scheme, &str), Error> {
    if let Some(rest) = strip_prefix_ignore_case(text, "https://") {
        return Ok((Scheme::Https, rest));
    }
    if let Some(rest) = strip_prefix_ignore_case(text, "http://") {
        return Ok((Scheme::Http, rest));
    }
    if text.contains("://") {
        Err(invalid(
            "unsupported scheme; only http:// and https:// are supported",
        ))
    } else {
        Err(invalid("URL does not start with http:// or https://"))
    }
}

/// The parts of an authority: host text, whether it was in brackets, and the unparsed port text.
struct Authority<'a> {
    host: &'a str,
    bracketed: bool,
    port: Option<&'a str>,
}

/// Splits `host[:port]` or `[ipv6][:port]`.
fn split_authority(authority: &str) -> Result<Authority<'_>, Error> {
    if authority.contains('@') {
        return Err(invalid(
            "URL contains user information (user@host); send credentials in headers instead",
        ));
    }
    if authority.is_empty() {
        return Err(invalid("URL has no host"));
    }
    if let Some(bracketed) = authority.strip_prefix('[') {
        let Some((inside, after)) = bracketed.split_once(']') else {
            return Err(invalid("IPv6 address is missing its closing ]"));
        };
        if after.is_empty() {
            return Ok(Authority {
                host: inside,
                bracketed: true,
                port: None,
            });
        }
        return match after.strip_prefix(':') {
            Some(port) => Ok(Authority {
                host: inside,
                bracketed: true,
                port: Some(port),
            }),
            None => Err(invalid("unexpected characters after the IPv6 address")),
        };
    }
    match authority.split_once(':') {
        Some((host_text, port)) => Ok(Authority {
            host: host_text,
            bracketed: false,
            port: Some(port),
        }),
        None => Ok(Authority {
            host: authority,
            bracketed: false,
            port: None,
        }),
    }
}

fn parse_port(text: &str) -> Result<u16, Error> {
    if text.is_empty() {
        return Err(invalid("port is empty"));
    }
    if text.len() > 5 {
        return Err(invalid("port is out of range (1-65535)"));
    }
    let mut value: u32 = 0;
    for b in text.as_bytes() {
        match *b {
            b'0'..=b'9' => value = value * 10 + u32::from(*b - b'0'),
            _ => return Err(invalid("port is not a number")),
        }
    }
    if value == 0 || value > 65535 {
        return Err(invalid("port is out of range (1-65535)"));
    }
    Ok(value as u16)
}

/// The request target: the path and query with the fragment removed, "/" when empty.
fn path_and_query(tail: &str) -> String {
    let without_fragment = match tail.split_once('#') {
        Some((before, _)) => before,
        None => tail,
    };
    if without_fragment.is_empty() {
        return String::from("/");
    }
    if without_fragment.starts_with('?') {
        return format!("/{without_fragment}");
    }
    String::from(without_fragment)
}

/// Joins a base path (which may end in '/' and may carry a query) and a suffix such as
/// "/v1/messages" with exactly one '/' between them. Queries of both are kept, base first. The
/// result always starts with '/'.
pub fn join_path(base_path: &str, suffix: &str) -> String {
    let (base, base_query) = split_query(base_path);
    let (suffix_path, suffix_query) = split_query(suffix);
    let mut suffix_trimmed = suffix_path;
    while let Some(rest) = suffix_trimmed.strip_prefix('/') {
        suffix_trimmed = rest;
    }
    let mut joined = String::with_capacity(base_path.len() + suffix.len() + 2);
    if suffix_trimmed.is_empty() {
        // Nothing to add: keep the base as it is, trailing slash included.
        if !base.starts_with('/') {
            joined.push('/');
        }
        joined.push_str(base);
        if suffix_path.ends_with('/') && !joined.ends_with('/') {
            joined.push('/');
        }
    } else {
        let base_trimmed = base.trim_end_matches('/');
        if !base_trimmed.is_empty() && !base_trimmed.starts_with('/') {
            joined.push('/');
        }
        joined.push_str(base_trimmed);
        joined.push('/');
        joined.push_str(suffix_trimmed);
    }
    if !base_query.is_empty() {
        joined.push('?');
        joined.push_str(base_query);
    }
    if !suffix_query.is_empty() {
        joined.push(if base_query.is_empty() { '?' } else { '&' });
        joined.push_str(suffix_query);
    }
    joined
}

/// Splits `path?query#fragment` into path and query, dropping the fragment.
fn split_query(text: &str) -> (&str, &str) {
    let without_fragment = match text.split_once('#') {
        Some((before, _)) => before,
        None => text,
    };
    match without_fragment.split_once('?') {
        Some((path, query)) => (path, query),
        None => (without_fragment, ""),
    }
}
