#!/usr/bin/env python3
"""Generates crates/ri_agent/src/checks/golden_data.rs from the faux-server recordings.

Run from the repository root:

    python3 tools/gen_agent_goldens.py

Reads tests/faux/scenarios/*.json and tests/faux/golden/pi/<name>/ and writes, per scenario:

- the prompt;
- every scripted response exactly as tests/faux/server.py sends it (its own encoder functions are
  imported), with a fixed Date header. Rust raw strings cannot hold a carriage return, so the
  response head is stored as LF-separated lines and an SSE body as its LF-only event frames; the
  checks put back the CRLFs and the chunked framing (one chunk per frame, as server.py writes them);
- the tool results Pi produced, taken from the recorded requests, with whether Pi ran the tool;
- every recorded request: the fields shared by all requests (everything but `messages`) once for
  all scenarios, then for each request only the messages it adds to the previous one. The checks
  rebuild every full body (dropping the previous request's `cache_control` marker, which moves to
  the new last message) and compare it; this script checks the reconstruction before writing;
- the recorded stdout, stderr and exit code.

Standard library only; the output depends only on the input files.
"""

import copy
import http
import importlib.util
import json
import os
import sys

ROOT = os.getcwd()
FAUX = os.path.join(ROOT, "tests", "faux")
OUT = os.path.join(ROOT, "crates", "ri_agent", "src", "checks", "golden_data.rs")
DATE = "Thu, 01 Jan 2026 00:00:00 GMT"


def load_server():
    spec = importlib.util.spec_from_file_location("faux_server", os.path.join(FAUX, "server.py"))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def read(path):
    with open(path, encoding="utf-8", newline="") as handle:
        return handle.read()


def compact(value):
    return json.dumps(value, ensure_ascii=False, separators=(",", ":"))


def reason(status):
    try:
        return http.HTTPStatus(status).phrase
    except ValueError:
        return ""


def head(status, headers):
    lines = [f"HTTP/1.1 {status} {reason(status)}", "Server: faux-anthropic/1", f"Date: {DATE}"]
    lines += [f"{name}: {value}" for name, value in headers]
    return "\n".join(lines)


def sse_response(seq, events):
    frames = []
    for name, payload in events:
        frames.append(f"event: {name}\ndata: {compact(payload)}\n\n")
    headers = [("content-type", "text/event-stream"), ("cache-control", "no-cache"),
               ("transfer-encoding", "chunked"), ("request-id", f"req_faux_{seq:04d}")]
    return {"head": head(200, headers), "chunked": True, "body": "".join(frames)}


def json_response(status, payload, extra):
    data = json.dumps(payload)
    headers = [("content-type", "application/json"), ("content-length", str(len(data.encode("utf-8"))))]
    headers += [(name, str(value)) for name, value in extra.items()]
    return {"head": head(status, headers), "chunked": False, "body": data}


def encode_response(server, response, seq, model):
    """Mirrors Handler.do_POST of server.py."""
    kind = response.get("type", "message")
    if kind == "http_error":
        error = response.get("error", {"type": "api_error", "message": "scripted error"})
        payload = {"type": "error", "error": error, "request_id": f"req_faux_{seq:04d}"}
        extra = {"request-id": f"req_faux_{seq:04d}", **response.get("headers", {})}
        return json_response(response["status"], payload, extra)
    if kind == "stream_error":
        return sse_response(seq, server.stream_error_events(response, seq, model))
    return sse_response(seq, server.message_events(response, seq, model))


def strip_last_marker(messages):
    out = copy.deepcopy(messages)
    if out:
        content = out[-1].get("content")
        if isinstance(content, list) and content and isinstance(content[-1], dict):
            content[-1].pop("cache_control", None)
    return out


def split_requests(bodies):
    """The shared fields and, per request, the messages added to the previous request."""
    template = None
    added = []
    previous = []
    for body in bodies:
        fields = {key: ([] if key == "messages" else value) for key, value in body.items()}
        if template is None:
            template = fields
        elif compact(template) != compact(fields):
            raise SystemExit("requests differ in fields other than messages; extend the generator")
        messages = body["messages"]
        base = strip_last_marker(previous)
        if compact(messages[: len(base)]) != compact(base):
            raise SystemExit("a request does not extend the previous one; extend the generator")
        new = messages[len(base):]
        if compact(base + new) != compact(messages):
            raise SystemExit("reconstruction failed")
        added.append(new)
        previous = messages
    return template, added


def tool_results(responses, bodies):
    """Pi's results for every scripted tool call, in call order."""
    results = {}
    for body in bodies:
        for message in body["messages"]:
            if message["role"] != "user" or not isinstance(message["content"], list):
                continue
            for block in message["content"]:
                if block.get("type") == "tool_result":
                    results[block["tool_use_id"]] = block
    out = []
    for response in responses:
        executed = response.get("stop_reason") != "max_tokens"
        for block in response.get("content", []):
            if block.get("type") != "tool_use" or block["id"] not in results:
                continue
            result = results[block["id"]]
            content = result["content"]
            if not isinstance(content, str):
                raise SystemExit("non-text tool result; extend the generator")
            out.append({"id": block["id"], "name": block["name"], "text": content,
                        "is_error": bool(result["is_error"]), "executed": executed})
    return out


def rust_str(text):
    if "\r" in text:
        return json.dumps(text)  # JSON escapes are valid Rust escapes for this text
    hashes = 1
    while ('"' + "#" * hashes) in text:
        hashes += 1
    return "r" + "#" * hashes + '"' + text + '"' + "#" * hashes


def scenario_entry(server, name):
    scenario = json.loads(read(os.path.join(FAUX, "scenarios", f"{name}.json")))
    golden = os.path.join(FAUX, "golden", "pi", name)
    entries = [json.loads(line) for line in read(os.path.join(golden, "requests.jsonl")).splitlines() if line]
    bodies = [entry["body"] for entry in entries]
    model = bodies[0].get("model", "") if bodies else ""
    responses = [encode_response(server, response, index + 1, model)
                 for index, response in enumerate(scenario["responses"])]
    template, added = split_requests(bodies)
    return {
        "name": name,
        "prompt": scenario["prompt"],
        "responses": responses,
        "tool_results": tool_results(scenario["responses"], bodies),
        "template": template,
        "added": [compact(messages) for messages in added],
        "stdout": read(os.path.join(golden, "stdout.txt")),
        "stderr": read(os.path.join(golden, "stderr.txt")),
        "exit_code": int(read(os.path.join(golden, "exit_code.txt")).strip()),
    }


def ident(name):
    return name.replace("-", "_")


HELPERS = [
    "",
    "fn add_response(",
    "    list: &mut Vec<GoldenResponse>,",
    "    head: &'static str,",
    "    chunked: bool,",
    "    body: &'static str,",
    ") {",
    "    list.push(GoldenResponse {",
    "        head,",
    "        chunked,",
    "        body,",
    "    });",
    "}",
    "",
    "fn add_tool_result(",
    "    list: &mut Vec<GoldenToolResult>,",
    "    id: &'static str,",
    "    name: &'static str,",
    "    text: &'static str,",
    "    is_error: bool,",
    "    executed: bool,",
    ") {",
    "    list.push(GoldenToolResult {",
    "        id,",
    "        name,",
    "        text,",
    "        is_error,",
    "        executed,",
    "    });",
    "}",
    "",
    "fn add_text(list: &mut Vec<&'static str>, text: &'static str) {",
    "    list.push(text);",
    "}",
]


def render(scenarios, template):
    out = [
        "//! The faux-server recordings of Pi 1.10.0, as data for the replay checks.",
        "//!",
        "//! @generated by tools/gen_agent_goldens.py from tests/faux/. Do not edit by hand.",
        "",
        "use crate::checks::golden::{GoldenResponse, GoldenScenario, GoldenToolResult};",
        "",
        "/// Every request body field but `messages` (which is empty here), shared by all recordings.",
        "pub fn request_template() -> &'static str {",
        f"    {rust_str(compact(template))}",
        "}",
        "",
        "/// The recorded scenarios, by name.",
        "pub fn scenario_names() -> Vec<&'static str> {",
        "    vec![",
        *[f"        {json.dumps(s['name'])}," for s in scenarios],
        "    ]",
        "}",
        "",
        "/// One recorded scenario.",
        "pub fn scenario(name: &str) -> Option<GoldenScenario> {",
        "    match name {",
    ]
    out += [f"        {json.dumps(s['name'])} => Some({ident(s['name'])}())," for s in scenarios]
    out += ["        _ => None,", "    }", "}"]
    for s in scenarios:
        out += ["", f"fn {ident(s['name'])}() -> GoldenScenario {{"]
        out.append(f"    let {'mut ' if s['responses'] else ''}responses: Vec<GoldenResponse> = Vec::new();")
        for response in s["responses"]:
            out += ["    add_response(",
                    "        &mut responses,",
                    f"        {rust_str(response['head'])},",
                    f"        {'true' if response['chunked'] else 'false'},",
                    f"        {rust_str(response['body'])},",
                    "    );"]
        out.append(f"    let {'mut ' if s['tool_results'] else ''}tool_results: Vec<GoldenToolResult> = Vec::new();")
        for result in s["tool_results"]:
            out += ["    add_tool_result(",
                    "        &mut tool_results,",
                    f"        {rust_str(result['id'])},",
                    f"        {rust_str(result['name'])},",
                    f"        {rust_str(result['text'])},",
                    f"        {'true' if result['is_error'] else 'false'},",
                    f"        {'true' if result['executed'] else 'false'},",
                    "    );"]
        out.append(f"    let {'mut ' if s['added'] else ''}added_messages: Vec<&'static str> = Vec::new();")
        for added in s["added"]:
            out += ["    add_text(", "        &mut added_messages,", f"        {rust_str(added)},", "    );"]
        out += ["    GoldenScenario {",
                f"        name: {json.dumps(s['name'])},",
                f"        prompt: {rust_str(s['prompt'])},",
                "        responses,",
                "        tool_results,",
                "        added_messages,",
                f"        stdout: {rust_str(s['stdout'])},",
                f"        stderr: {rust_str(s['stderr'])},",
                f"        exit_code: {s['exit_code']},",
                "    }",
                "}"]
    out += HELPERS
    return "\n".join(out) + "\n"


def main():
    server = load_server()
    names = sorted(name[: -len(".json")] for name in os.listdir(os.path.join(FAUX, "scenarios"))
                   if name.endswith(".json"))
    scenarios = [scenario_entry(server, name) for name in names]
    template = scenarios[0]["template"]
    for s in scenarios:
        if compact(s["template"]) != compact(template):
            raise SystemExit(f"{s['name']}: request fields differ from the other recordings")
    text = render(scenarios, template)
    with open(OUT, "w", encoding="utf-8", newline="\n") as handle:
        handle.write(text)
    print(f"wrote {os.path.relpath(OUT, ROOT)}: {len(scenarios)} scenarios, {len(text)} bytes")


if __name__ == "__main__":
    sys.exit(main())
