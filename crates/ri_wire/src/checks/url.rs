//! URL parsing and path-joining checks.

use crate::checks::support::{expect, expect_any_error, expect_eq};
use crate::error::Error;
use crate::url::{HostKind, Scheme, Url, join_path};

pub const NAMES: &[&str] = &[
    "url_accepts_valid_urls",
    "url_rejects_invalid_urls",
    "url_reject_reasons",
    "url_authority_and_host_header",
    "url_join_path",
];

pub fn run(name: &str) -> Option<Result<(), String>> {
    let result = match name {
        "url_accepts_valid_urls" => check_accepts_valid_urls(),
        "url_rejects_invalid_urls" => check_rejects_invalid_urls(),
        "url_reject_reasons" => check_reject_reasons(),
        "url_authority_and_host_header" => check_authority_and_host_header(),
        "url_join_path" => check_join_path(),
        _ => return None,
    };
    Some(result)
}

/// One accepted URL and what it should parse to.
struct Accepted {
    input: &'static str,
    scheme: Scheme,
    host: &'static str,
    kind: HostKind,
    port: u16,
    path: &'static str,
}

fn ok(
    input: &'static str,
    scheme: Scheme,
    host: &'static str,
    kind: HostKind,
    port: u16,
    path: &'static str,
) -> Accepted {
    Accepted {
        input,
        scheme,
        host,
        kind,
        port,
        path,
    }
}

fn accepted_cases() -> Vec<Accepted> {
    use HostKind::{Ipv4, Ipv6, Name};
    use Scheme::{Http, Https};
    vec![
        ok(
            "https://api.anthropic.com",
            Https,
            "api.anthropic.com",
            Name,
            443,
            "/",
        ),
        ok(
            "https://api.anthropic.com/",
            Https,
            "api.anthropic.com",
            Name,
            443,
            "/",
        ),
        ok(
            "http://localhost:11434/v1",
            Http,
            "localhost",
            Name,
            11434,
            "/v1",
        ),
        ok(
            "HTTPS://API.Example.COM/V1/",
            Https,
            "api.example.com",
            Name,
            443,
            "/V1/",
        ),
        ok(
            "http://127.0.0.1:8080/x?y=1",
            Http,
            "127.0.0.1",
            Ipv4,
            8080,
            "/x?y=1",
        ),
        ok("http://0.0.0.0", Http, "0.0.0.0", Ipv4, 80, "/"),
        ok(
            "http://255.255.255.255:1/",
            Http,
            "255.255.255.255",
            Ipv4,
            1,
            "/",
        ),
        ok("http://[::1]:8080/", Http, "::1", Ipv6, 8080, "/"),
        ok(
            "https://[2001:DB8::1]",
            Https,
            "2001:db8::1",
            Ipv6,
            443,
            "/",
        ),
        ok("http://[::]", Http, "::", Ipv6, 80, "/"),
        ok(
            "http://[1:2:3:4:5:6:7:8]/",
            Http,
            "1:2:3:4:5:6:7:8",
            Ipv6,
            80,
            "/",
        ),
        ok(
            "http://[::ffff:192.0.2.1]/",
            Http,
            "::ffff:192.0.2.1",
            Ipv6,
            80,
            "/",
        ),
        ok("http://[1::]", Http, "1::", Ipv6, 80, "/"),
        ok(
            "https://h.example?key=abc",
            Https,
            "h.example",
            Name,
            443,
            "/?key=abc",
        ),
        ok(
            "https://h.example/p#frag",
            Https,
            "h.example",
            Name,
            443,
            "/p",
        ),
        ok("https://h.example#frag", Https, "h.example", Name, 443, "/"),
        ok(
            "https://my_host-1.internal:65535/a/b",
            Https,
            "my_host-1.internal",
            Name,
            65535,
            "/a/b",
        ),
        ok("http://x:443/", Http, "x", Name, 443, "/"),
        ok(
            "https://h/a%20b?q=%2F",
            Https,
            "h",
            Name,
            443,
            "/a%20b?q=%2F",
        ),
        ok("http://h:080/", Http, "h", Name, 80, "/"),
    ]
}

fn check_accepts_valid_urls() -> Result<(), String> {
    for case in accepted_cases() {
        let url =
            Url::parse(case.input).map_err(|error: Error| format!("{}: {error}", case.input))?;
        let expected = Url {
            scheme: case.scheme,
            host: String::from(case.host),
            host_kind: case.kind,
            port: case.port,
            path: String::from(case.path),
        };
        expect_eq(case.input, &expected, &url)?;
    }
    Ok(())
}

const REJECTED: &[&str] = &[
    "",
    "api.anthropic.com",
    "ftp://example.com/",
    "ws://example.com/",
    "https:/example.com",
    "https://",
    "https:///path",
    "https://:443/",
    "https://user@example.com/",
    "https://user:pass@example.com/",
    "https://example.com:/",
    "https://example.com:0/",
    "https://example.com:65536/",
    "https://example.com:123456/",
    "https://example.com:-1/",
    "https://example.com:8a/",
    "https://example.com:80:80/",
    "https://exa mple.com/",
    " https://example.com/",
    "https://example.com/ ",
    "https://example.com/a\tb",
    "https://example.com/\r\nHost: evil",
    "https://example.com/\0",
    "https://ex\u{e4}mple.com/",
    "https://example.com/\u{e4}",
    "https://example.com\\path",
    "https://exa%6dple.com/",
    "https://example..com/",
    "https://.example.com/",
    "https://example.com./",
    "https://-example.com/",
    "https://example-.com/",
    "https://256.0.0.1/",
    "https://1.2.3/",
    "https://1.2.3.4.5/",
    "https://01.2.3.4/",
    "https://0x7f.0.0.1/",
    "https://1234/",
    "https://[::1/",
    "https://[::1]x/",
    "https://[]/",
    "https://[1:2:3:4:5:6:7:8:9]/",
    "https://[1:2:3:4:5:6:7]/",
    "https://[1::2::3]/",
    "https://[12345::]/",
    "https://[::g]/",
    "https://[fe80::1%25eth0]/",
    "https://[::1.2.3]/",
    "https://[1.2.3.4]/",
    "https://::1/",
];

fn check_rejects_invalid_urls() -> Result<(), String> {
    for input in REJECTED {
        let error = expect_any_error(format!("{input:?}").as_str(), Url::parse(input))?;
        expect(
            format!("{input:?} gives {error:?}").as_str(),
            matches!(error, Error::InvalidUrl { .. }),
        )?;
    }
    let long = format!("https://example.com/{}", "a".repeat(9000));
    expect_any_error("very long URL", Url::parse(long.as_str()))?;
    let long_label = format!("https://{}.com/", "a".repeat(64));
    expect_any_error("64-character label", Url::parse(long_label.as_str()))?;
    Ok(())
}

fn check_reject_reasons() -> Result<(), String> {
    let cases: &[(&str, &str)] = &[
        (
            "https://user:pass@h/",
            "URL contains user information (user@host); send credentials in headers instead",
        ),
        ("https:///x", "URL has no host"),
        ("https://h:0/", "port is out of range (1-65535)"),
        ("https://h:99999/", "port is out of range (1-65535)"),
        ("https://h:/", "port is empty"),
        ("https://h:8o/", "port is not a number"),
        (
            "ftp://h/",
            "unsupported scheme; only http:// and https:// are supported",
        ),
        ("h/x", "URL does not start with http:// or https://"),
        (
            "https://h/a b",
            "URL contains whitespace or a control character",
        ),
    ];
    for case in cases {
        let error = expect_any_error(case.0, Url::parse(case.0))?;
        expect_eq(case.0, &Error::InvalidUrl { reason: case.1 }, &error)?;
    }
    // The message must not echo the URL, which may hold a key.
    let error = expect_any_error("secret", Url::parse("https://h/?key=SECRET value"))?;
    expect(
        "message hides the URL",
        !error.to_string().contains("SECRET"),
    )
}

fn check_authority_and_host_header() -> Result<(), String> {
    let cases: &[(&str, &str, &str, bool)] = &[
        (
            "https://api.anthropic.com/v1",
            "api.anthropic.com:443",
            "api.anthropic.com",
            true,
        ),
        (
            "http://localhost:11434",
            "localhost:11434",
            "localhost:11434",
            false,
        ),
        ("http://[::1]/", "[::1]:80", "[::1]", false),
        ("https://[::1]:8443/", "[::1]:8443", "[::1]:8443", true),
        (
            "http://10.0.0.1:443/",
            "10.0.0.1:443",
            "10.0.0.1:443",
            false,
        ),
    ];
    for case in cases {
        let url = Url::parse(case.0).map_err(|error: Error| format!("{}: {error}", case.0))?;
        expect_eq(
            format!("{} authority", case.0).as_str(),
            &String::from(case.1),
            &url.authority(),
        )?;
        expect_eq(
            format!("{} host header", case.0).as_str(),
            &String::from(case.2),
            &url.host_header(),
        )?;
        expect_eq(format!("{} tls", case.0).as_str(), &case.3, &url.is_tls())?;
    }
    expect_eq("scheme text", &"https", &Scheme::Https.as_str())
}

fn check_join_path() -> Result<(), String> {
    let cases: &[(&str, &str, &str)] = &[
        ("/", "/v1/messages", "/v1/messages"),
        ("", "/v1/messages", "/v1/messages"),
        ("", "v1/messages", "/v1/messages"),
        ("/api", "/v1/messages", "/api/v1/messages"),
        ("/api/", "/v1/messages", "/api/v1/messages"),
        ("/api//", "//v1/messages", "/api/v1/messages"),
        ("/api", "v1/messages", "/api/v1/messages"),
        ("api", "messages", "/api/messages"),
        ("/api/v1", "", "/api/v1"),
        ("/api/v1/", "", "/api/v1/"),
        ("/api", "/", "/api/"),
        ("", "", "/"),
        (
            "/openai?api-version=1",
            "/chat/completions",
            "/openai/chat/completions?api-version=1",
        ),
        ("/base/?a=1", "/x?b=2", "/base/x?a=1&b=2"),
        ("/base", "/x?b=2", "/base/x?b=2"),
        ("/base#frag", "/x", "/base/x"),
        ("/v1/", "/models/", "/v1/models/"),
    ];
    for case in cases {
        expect_eq(
            format!("join_path({:?}, {:?})", case.0, case.1).as_str(),
            &String::from(case.2),
            &join_path(case.0, case.1),
        )?;
    }
    // Joining under a parsed base URL.
    let base = Url::parse("https://gateway.example/anthropic/")
        .map_err(|error: Error| error.to_string())?;
    expect_eq(
        "under a base URL",
        &String::from("/anthropic/v1/messages"),
        &join_path(base.path.as_str(), "/v1/messages"),
    )
}
