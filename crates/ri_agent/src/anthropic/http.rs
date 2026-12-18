//! The HTTP request around a body: target, headers and the serialised bytes.
//!
//! Deliberate differences from what Pi (through the Anthropic SDK) sends:
//! - `anthropic-version` is the current API version, `2026-10-21` (the SDK sends `2023-06-01`);
//! - the target is plain `/v1/messages` (the SDK's beta client adds `?beta=true`; per-tool
//!   `eager_input_streaming` needs no beta flag);
//! - `accept: text/event-stream` (the SDK says `application/json` although it streams);
//! - `connection: close`, because Ri opens one connection per request;
//! - no `x-stainless-*`, `anthropic-dangerous-direct-browser-access`, `accept-language`,
//!   `sec-fetch-mode` or `accept-encoding` (Ri cannot decode gzip);
//! - the user agent is `ri/<version>`.

use ri_wire::Error;
use ri_wire::http::write_request;
use ri_wire::url::{Url, join_path};

/// The API version Ri speaks.
pub const API_VERSION: &str = "2026-10-21";

/// How the request is authenticated.
#[derive(Clone, PartialEq, Eq)]
pub enum Auth {
    /// Sent as `x-api-key`.
    ApiKey(String),
    /// Sent as `authorization: Bearer <token>` (the caller reads `ANTHROPIC_AUTH_TOKEN`).
    Bearer(String),
}

/// `ri/<version>`.
pub fn user_agent(version: &str) -> String {
    format!("ri/{version}")
}

/// `/v1/messages` under the base URL's path (its query, if any, is kept).
pub fn request_target(base: &Url) -> String {
    join_path(base.path.as_str(), "/v1/messages")
}

/// The request headers, in the order they are written. `content-length` is added by `write_request`.
pub fn request_headers(auth: &Auth, user_agent: &str, host: &str) -> Vec<(String, String)> {
    let mut headers: Vec<(String, String)> = Vec::with_capacity(8);
    headers.push((String::from("host"), host.to_string()));
    headers.push((String::from("anthropic-version"), String::from(API_VERSION)));
    match auth {
        Auth::ApiKey(key) => headers.push((String::from("x-api-key"), key.clone())),
        Auth::Bearer(token) => {
            headers.push((String::from("authorization"), format!("Bearer {token}")))
        }
    }
    headers.push((
        String::from("content-type"),
        String::from("application/json"),
    ));
    headers.push((String::from("accept"), String::from("text/event-stream")));
    headers.push((String::from("user-agent"), user_agent.to_string()));
    headers.push((String::from("connection"), String::from("close")));
    headers
}

/// The complete request bytes. Errors never quote header values, so a key or token cannot leak
/// through them.
pub fn build_http_request(
    url: &Url,
    auth: &Auth,
    user_agent: &str,
    body: &str,
) -> Result<Vec<u8>, Error> {
    let headers = request_headers(auth, user_agent, url.host_header().as_str());
    let mut out: Vec<u8> = Vec::with_capacity(body.len() + 512);
    write_request(
        &mut out,
        "POST",
        request_target(url).as_str(),
        headers.as_slice(),
        body.as_bytes(),
    )?;
    Ok(out)
}
