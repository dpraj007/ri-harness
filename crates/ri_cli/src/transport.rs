//! Sends one HTTP request and hands the raw response bytes to a sink as they arrive.
//!
//! Rattle's standard library has TCP but no TLS. So `http://` URLs are handled here over a plain
//! socket, and `https://` URLs are handed to a `curl` child process, which is asked for the raw
//! response (status line, headers and undecoded body) so both paths feed the same parser.

use ri_wire::url::Url;

use crate::curl;
use crate::tcp;

/// Receives the raw bytes of an HTTP response.
pub trait ByteSink {
    /// Takes the next bytes. Returns `false` once the whole response has been seen, which ends the
    /// exchange.
    fn ri_cli_push_bytes(&mut self, bytes: &[u8]) -> bool;
}

/// One request to send. `headers` must not include `host` or `content-length`; the transport adds
/// them.
pub struct Request<'a> {
    pub url: &'a Url,
    pub method: &'a str,
    pub headers: &'a [(String, String)],
    pub body: &'a [u8],
}

/// Sends the request and feeds the response to `sink`. An `Err` is a transport failure (could not
/// connect, the connection broke, `curl` is missing); an HTTP error status is not an `Err`, it is
/// part of the response the sink receives.
pub fn send(request: &Request<'_>, sink: &mut dyn ByteSink) -> Result<(), String> {
    if request.url.is_tls() { curl::send(request, sink) } else { tcp::send(request, sink) }
}
