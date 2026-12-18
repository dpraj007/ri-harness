//! The plain-TCP transport for `http://` URLs.

use std::io::Read;
use std::io::Write;
use std::net::Shutdown;
use std::net::TcpStream;
use std::time::Duration;

use ri_wire::http::write_request;

use crate::transport::ByteSink;
use crate::transport::Request;

/// A model can pause for a long time between chunks, but not forever.
const READ_TIMEOUT: Duration = Duration::from_secs(600);
const WRITE_TIMEOUT: Duration = Duration::from_secs(60);
const READ_BUFFER_BYTES: usize = 16 * 1024;

pub fn send(request: &Request<'_>, sink: &mut dyn ByteSink) -> Result<(), String> {
    let url = request.url;

    let mut headers: Vec<(String, String)> = Vec::with_capacity(request.headers.len() + 1);
    headers.push((String::from("host"), url.host_header()));
    for (name, value) in request.headers {
        headers.push((name.clone(), value.clone()));
    }

    let mut bytes: Vec<u8> = Vec::with_capacity(request.body.len() + 512);
    write_request(&mut bytes, request.method, url.path.as_str(), headers.as_slice(), request.body)
        .map_err(|error: ri_wire::Error| format!("could not build the request: {error}"))?;

    let address: (&str, u16) = (url.host.as_str(), url.port);
    let mut stream: TcpStream = TcpStream::connect(address)
        .map_err(|error: std::io::Error| format!("could not connect to {}: {error}", url.authority()))?;
    // Requests are small and sent in one write, so there is nothing for Nagle's algorithm to batch.
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(READ_TIMEOUT));
    let _ = stream.set_write_timeout(Some(WRITE_TIMEOUT));

    stream
        .write_all(bytes.as_slice())
        .map_err(|error: std::io::Error| format!("could not send the request to {}: {error}", url.authority()))?;

    let mut buffer: Vec<u8> = vec![0u8; READ_BUFFER_BYTES];
    loop {
        let count: usize = match stream.read(buffer.as_mut_slice()) {
            Ok(count) => count,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(format!("the connection to {} failed: {error}", url.authority())),
        };
        if count == 0 {
            break;
        }
        let Some(chunk) = buffer.get(..count) else {
            break;
        };
        if !sink.ri_cli_push_bytes(chunk) {
            break;
        }
    }

    let _ = stream.shutdown(Shutdown::Both);
    Ok(())
}
