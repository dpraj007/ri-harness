//! The `read` tool.
//!
//! Behaviour and strings ported from Pi's `packages/coding-agent/src/core/tools/read.ts` (MIT,
//! Copyright (c) 2026 Earendil Inc.). The order of file-system calls is Pi's, because the first one to
//! fail decides the error text: `access(R_OK)` (or `lstat` per spelling, see `lookup.rs`), then
//! `open` + `read` of the first 4100 bytes to detect an image, then `open` + `read` of the text.
//!
//! Differences from Pi:
//! - Images are detected exactly as Pi does, but Ri cannot send image input yet, so an image is an
//!   error result naming the path (Pi returns the image as an attachment).
//! - The text is read whole into memory before the lines are selected (Pi streams it and keeps only
//!   the lines it shows). The output is the same.
//! - `offset` and `limit` are JavaScript numbers in Pi. Ri truncates each toward zero (saturating at
//!   the `i64` range; a value too large for a double counts as infinite). Pi's array slicing truncates
//!   too, so integer and most fractional values select the same lines; with both fractional, Pi can
//!   select one line more, and Pi prints fractional line numbers in its notices. The "Offset ... is
//!   beyond end of file" error prints the number as JavaScript would.
//!
//! Bytes that are not UTF-8 are replaced as Node's `Buffer.toString("utf-8")` does: one U+FFFD per
//! maximal invalid subpart, which `String::from_utf8_lossy` also does (checked in `checks::utf8`).

use ri_json::Json;

use crate::args::{self, NumberArg};
use crate::context::{ToolContext, ToolOutcome};
use crate::image::{SNIFF_BYTES, detect_image_mime_type};
use crate::js_number::js_number_text;
use crate::lookup::{FileLookup, find_file};
use crate::nodefs::{self, AccessMode};
use crate::paths::read_candidates;
use crate::tool_paths::{cwd_text, home_text};

const TOOL: &str = "read";

/// Runs `read` with `{path, offset?, limit?}`.
pub fn read_tool(context: &ToolContext, arguments: &Json) -> ToolOutcome {
    match run(context, arguments) {
        Ok(text) => ToolOutcome::ok(text),
        Err(text) => ToolOutcome::error(text),
    }
}

fn run(context: &ToolContext, arguments: &Json) -> Result<String, String> {
    args::check_object(TOOL, arguments)?;
    let path = args::required_string(TOOL, arguments, "path")?;
    let offset = args::optional_number(TOOL, arguments, "offset")?;
    let limit = args::optional_number(TOOL, arguments, "limit")?;
    let cwd = cwd_text(context)?;
    let home = home_text(context);
    let candidates = read_candidates(path, cwd.as_str(), crate::tool_paths::as_str(&home))?;
    let candidate = match find_file(&candidates, AccessMode::Read) {
        FileLookup::Found(candidate) => candidate,
        FileLookup::Failed(_, error) => return Err(error.message),
    };
    let absolute = candidate.absolute.as_str();
    if let Some(mime) = sniff_image(absolute)? {
        return Err(image_not_supported(candidate.spelling.as_str(), mime));
    }
    let bytes = read_text_bytes(absolute)?;
    let text = String::from_utf8_lossy(bytes.as_slice()).into_owned();
    let offset_value = offset.as_ref().map(|n: &NumberArg| n.truncated());
    let limit_value = limit.as_ref().map(|n: &NumberArg| n.truncated());
    ri_text::read_output(text.as_str(), candidate.spelling.as_str(), offset_value, limit_value)
        .map_err(|message: String| offset_error_as_js(message, offset.as_ref()))
}

/// The error text for an image file, which Ri cannot pass to the model yet.
pub fn image_not_supported(spelling: &str, mime: &str) -> String {
    format!("Cannot read image file {spelling} [{mime}]: ri does not support image input yet.")
}

/// Pi's `detectSupportedImageMimeTypeFromFile`: `open`, then `read` of up to 4100 bytes.
fn sniff_image(absolute: &str) -> Result<Option<&'static str>, String> {
    let mut file = nodefs::open_read(absolute).map_err(|e: crate::node_errors::NodeError| e.message)?;
    let head = nodefs::read_up_to(&mut file, SNIFF_BYTES).map_err(|e: crate::node_errors::NodeError| e.message)?;
    Ok(detect_image_mime_type(head.as_slice()))
}

/// Pi's local read stream: a regular file up to the size it had when opened (so a growing file still
/// ends), anything else (a size of 0, as /proc files report) until end of file.
fn read_text_bytes(absolute: &str) -> Result<Vec<u8>, String> {
    let mut file = nodefs::open_read(absolute).map_err(|e: crate::node_errors::NodeError| e.message)?;
    let size = match std::fs::metadata(absolute) {
        Ok(metadata) if metadata.is_file() => metadata.len(),
        _ => 0,
    };
    let bytes = if size > 0 { nodefs::read_up_to(&mut file, size) } else { nodefs::read_rest(&mut file) };
    bytes.map_err(|e: crate::node_errors::NodeError| e.message)
}

/// `read_output` prints the truncated offset; Pi prints the argument as a JavaScript number.
fn offset_error_as_js(message: String, offset: Option<&NumberArg>) -> String {
    let Some(offset) = offset else {
        return message;
    };
    if offset.is_exact_integer() {
        return message;
    }
    let printed = format!("Offset {} is beyond", offset.truncated());
    let Some(rest) = message.strip_prefix(printed.as_str()) else {
        return message;
    };
    match js_number_text(offset.text.as_str(), offset.value) {
        Some(js) => format!("Offset {js} is beyond{rest}"),
        None => message,
    }
}
