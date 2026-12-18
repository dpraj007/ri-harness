//! Checks for the transports.

use std::io::Read;
use std::io::Write;
use std::net::TcpListener;
use std::net::TcpStream;
use std::thread;
use std::thread::JoinHandle;

use ri_wire::url::Url;

use crate::checks::support::expect;
use crate::checks::support::expect_eq;
use crate::curl;
use crate::tcp;
use crate::transport::ByteSink;
use crate::transport::Request;

fn headers() -> Vec<(String, String)> {
    vec![
        (String::from("content-type"), String::from("application/json")),
        (String::from("x-api-key"), String::from("key \"with\" quotes\\")),
    ]
}

pub fn check_curl_config_exact() -> Result<(), String> {
    let url: Url = Url::parse("https://api.example.com/v1/messages").map_err(|error: ri_wire::Error| error.to_string())?;
    let headers: Vec<(String, String)> = headers();
    let request: Request<'_> = Request { url: &url, method: "POST", headers: headers.as_slice(), body: b"{}" };
    let config: String = curl::build_config(&request, "https://api.example.com/v1/messages", "/tmp/ri-request-abc.json")?;
    let expected: &str = "url = \"https://api.example.com/v1/messages\"\n\
request = \"POST\"\n\
header = \"content-type: application/json\"\n\
header = \"x-api-key: key \\\"with\\\" quotes\\\\\"\n\
header = \"Expect:\"\n\
data-binary = \"@/tmp/ri-request-abc.json\"\n\
connect-timeout = 30\n";
    expect_eq("curl config", config.as_str(), expected)
}

pub fn check_curl_config_rejects_injection() -> Result<(), String> {
    let url: Url = Url::parse("https://api.example.com/").map_err(|error: ri_wire::Error| error.to_string())?;
    let bad_headers: [(&str, &str); 4] = [
        ("x-api-key", "abc\nurl = \"https://evil.example\""),
        ("x-api-key", "abc\r\nheader = \"x: y\""),
        ("bad\nname", "value"),
        ("name: with-colon", "value"),
    ];
    for (name, value) in &bad_headers {
        let headers: Vec<(String, String)> = vec![(String::from(*name), String::from(*value))];
        let request: Request<'_> = Request { url: &url, method: "POST", headers: headers.as_slice(), body: b"" };
        if curl::build_config(&request, "https://api.example.com/", "/tmp/body").is_ok() {
            return Err(format!("a header with a line break or colon in its name was accepted: {name:?}"));
        }
    }
    let request: Request<'_> = Request { url: &url, method: "POST", headers: &[], body: b"" };
    expect("a URL with a line break is refused", curl::build_config(&request, "https://a/\nurl = x", "/tmp/body").is_err())?;
    expect("a body path with a line break is refused", curl::build_config(&request, "https://a/", "/tmp/b\nody").is_err())
}

pub fn check_curl_arguments_hold_no_secrets() -> Result<(), String> {
    let arguments: Vec<String> = curl::arguments();
    expect("the config comes from standard input", arguments.ends_with(&[String::from("--config"), String::from("-")]))?;
    for argument in &arguments {
        if !argument.starts_with('-') {
            return Err(format!("unexpected value on the command line: {argument}"));
        }
    }
    expect("the raw response is requested", arguments.contains(&String::from("--raw")) && arguments.contains(&String::from("--include")))
}

/// Collects everything, and can stop after seeing a marker.
struct Collect {
    bytes: Vec<u8>,
    stop_after: Option<Vec<u8>>,
    pushes: usize,
}

impl ByteSink for Collect {
    fn ri_cli_push_bytes(&mut self, bytes: &[u8]) -> bool {
        self.pushes += 1;
        self.bytes.extend_from_slice(bytes);
        match &self.stop_after {
            Some(marker) => !contains(self.bytes.as_slice(), marker.as_slice()),
            None => true,
        }
    }
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() {
        return true;
    }
    haystack.windows(needle.len()).any(|window: &[u8]| window == needle)
}

/// Accepts one connection, reads the request up to the end of its body, answers with `response`,
/// then (if `hold_open`) keeps the connection open until the client goes away.
fn serve_once(listener: TcpListener, response: Vec<u8>, hold_open: bool) -> JoinHandle<Result<Vec<u8>, String>> {
    thread::spawn(move || -> Result<Vec<u8>, String> {
        let (mut stream, _): (TcpStream, std::net::SocketAddr) =
            listener.accept().map_err(|error: std::io::Error| format!("accept: {error}"))?;
        let mut request: Vec<u8> = Vec::new();
        let mut buffer: [u8; 1024] = [0u8; 1024];
        // The request in these checks ends with the body marker "END".
        while !contains(request.as_slice(), b"END") {
            let count: usize = stream.read(&mut buffer).map_err(|error: std::io::Error| format!("read: {error}"))?;
            if count == 0 {
                break;
            }
            request.extend_from_slice(&buffer[..count]);
        }
        stream.write_all(response.as_slice()).map_err(|error: std::io::Error| format!("write: {error}"))?;
        let _ = stream.flush();
        if hold_open {
            // Returns when the client closes its end.
            while let Ok(count) = stream.read(&mut buffer) {
                if count == 0 {
                    break;
                }
            }
        }
        Ok(request)
    })
}

fn local_listener() -> Result<(TcpListener, String), String> {
    let listener: TcpListener = TcpListener::bind("127.0.0.1:0").map_err(|error: std::io::Error| format!("bind: {error}"))?;
    let port: u16 = listener.local_addr().map_err(|error: std::io::Error| format!("local_addr: {error}"))?.port();
    Ok((listener, format!("http://127.0.0.1:{port}/v1/messages?x=1")))
}

pub fn check_tcp_round_trip() -> Result<(), String> {
    let (listener, url_text): (TcpListener, String) = local_listener()?;
    let response: &[u8] = b"HTTP/1.1 200 OK\r\ncontent-type: text/plain\r\ncontent-length: 5\r\n\r\nhello";
    let server: JoinHandle<Result<Vec<u8>, String>> = serve_once(listener, response.to_vec(), false);

    let url: Url = Url::parse(url_text.as_str()).map_err(|error: ri_wire::Error| error.to_string())?;
    let headers: Vec<(String, String)> = vec![(String::from("content-type"), String::from("application/json"))];
    let request: Request<'_> = Request { url: &url, method: "POST", headers: headers.as_slice(), body: b"{\"a\":1}END" };
    let mut sink: Collect = Collect { bytes: Vec::new(), stop_after: None, pushes: 0 };
    tcp::send(&request, &mut sink)?;

    let received: Vec<u8> = server.join().map_err(|_| String::from("the server thread panicked"))??;
    let received_text: String = String::from_utf8_lossy(received.as_slice()).into_owned();
    let expected_request: String = format!(
        "POST /v1/messages?x=1 HTTP/1.1\r\nhost: {}\r\ncontent-type: application/json\r\ncontent-length: 10\r\n\r\n{{\"a\":1}}END",
        url.host_header()
    );
    expect_eq("request on the wire", received_text.as_str(), expected_request.as_str())?;
    expect_eq("response bytes", String::from_utf8_lossy(sink.bytes.as_slice()).as_ref(), String::from_utf8_lossy(response).as_ref())
}

pub fn check_tcp_stops_when_sink_is_done() -> Result<(), String> {
    let (listener, url_text): (TcpListener, String) = local_listener()?;
    // The server never closes the connection, so the exchange ends only because the sink says so.
    let response: &[u8] = b"HTTP/1.1 200 OK\r\ntransfer-encoding: chunked\r\n\r\n5\r\nhello\r\n0\r\n\r\n";
    let server: JoinHandle<Result<Vec<u8>, String>> = serve_once(listener, response.to_vec(), true);

    let url: Url = Url::parse(url_text.as_str()).map_err(|error: ri_wire::Error| error.to_string())?;
    let request: Request<'_> = Request { url: &url, method: "POST", headers: &[], body: b"END" };
    let mut sink: Collect = Collect { bytes: Vec::new(), stop_after: Some(b"0\r\n\r\n".to_vec()), pushes: 0 };
    tcp::send(&request, &mut sink)?;

    server.join().map_err(|_| String::from("the server thread panicked"))??;
    expect("the whole response arrived before stopping", sink.bytes.as_slice() == response)
}

pub fn check_tcp_connect_failure_is_an_error() -> Result<(), String> {
    // Bind a port and close it again, so nothing is listening there.
    let (listener, url_text): (TcpListener, String) = local_listener()?;
    drop(listener);
    let url: Url = Url::parse(url_text.as_str()).map_err(|error: ri_wire::Error| error.to_string())?;
    let request: Request<'_> = Request { url: &url, method: "POST", headers: &[], body: b"END" };
    let mut sink: Collect = Collect { bytes: Vec::new(), stop_after: None, pushes: 0 };
    match tcp::send(&request, &mut sink) {
        Ok(()) => Err(String::from("connecting to a closed port should fail")),
        Err(message) => {
            expect("the error names the address", message.starts_with("could not connect to 127.0.0.1:"))?;
            expect("nothing was pushed", sink.pushes == 0)
        }
    }
}
