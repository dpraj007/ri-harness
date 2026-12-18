#!/usr/bin/env python3
"""Scripted fake Anthropic Messages endpoint for testing and benchmarking agent harnesses.

Every POST /v1/messages consumes the next scripted response from a scenario file and
either streams it as Anthropic server-sent events, returns an HTTP error, or emits an
in-stream error event. Each request is appended to a JSONL log so that what the harness
sent can be compared byte for byte against a golden recording.

Standard library only. See README.md in this directory for the scenario format.
"""

import argparse
import json
import sys
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import urlsplit

# Headers copied into the request log. The API key value is never logged, only its presence.
LOGGED_HEADERS = ("content-type", "anthropic-version", "anthropic-beta", "user-agent")

# Number of pieces each text, thinking and tool-input delta is split into.
DELTA_PIECES = 3


class ScenarioError(Exception):
    """The scenario file is malformed."""


def load_responses(path):
    """Read a scenario file and return its list of scripted responses, validated."""
    with open(path, "r", encoding="utf-8") as handle:
        scenario = json.load(handle)
    responses = scenario.get("responses")
    if not isinstance(responses, list):
        raise ScenarioError(f"{path}: 'responses' must be a list")
    for index, response in enumerate(responses):
        validate_response(index, response)
    return responses


def validate_response(index, response):
    """Fail fast on a scripted response the server would not know how to send."""
    if not isinstance(response, dict):
        raise ScenarioError(f"response {index}: must be an object")
    kind = response.get("type", "message")
    if kind == "message":
        content = response.get("content")
        if not isinstance(content, list):
            raise ScenarioError(f"response {index}: message needs a 'content' list")
        for block in content:
            if block.get("type") not in ("text", "tool_use", "thinking"):
                raise ScenarioError(f"response {index}: unsupported block {block.get('type')!r}")
            if block["type"] == "tool_use" and not {"id", "name", "input"} <= block.keys():
                raise ScenarioError(f"response {index}: tool_use needs id, name and input")
    elif kind == "http_error":
        if not isinstance(response.get("status"), int):
            raise ScenarioError(f"response {index}: http_error needs an integer 'status'")
    elif kind == "stream_error":
        if not isinstance(response.get("error"), dict):
            raise ScenarioError(f"response {index}: stream_error needs an 'error' object")
    else:
        raise ScenarioError(f"response {index}: unknown type {kind!r}")


def split_pieces(text, pieces=DELTA_PIECES):
    """Split a string into up to `pieces` non-empty consecutive parts (deterministic)."""
    if len(text) <= 1:
        return [text]
    size = max(1, -(-len(text) // pieces))
    return [text[i:i + size] for i in range(0, len(text), size)]


def usage_block(usage):
    """Anthropic usage object for message_start, with every counter present."""
    return {
        "input_tokens": usage.get("input_tokens", 0),
        "cache_creation_input_tokens": usage.get("cache_creation_input_tokens", 0),
        "cache_read_input_tokens": usage.get("cache_read_input_tokens", 0),
        "output_tokens": 1,
    }


def block_events(index, block):
    """SSE events (name, payload) for one content block."""
    kind = block["type"]
    if kind == "text":
        start = {"type": "text", "text": ""}
        deltas = [{"type": "text_delta", "text": part} for part in split_pieces(block["text"])]
    elif kind == "thinking":
        start = {"type": "thinking", "thinking": "", "signature": ""}
        deltas = [{"type": "thinking_delta", "thinking": part}
                  for part in split_pieces(block.get("thinking", ""))]
        deltas.append({"type": "signature_delta", "signature": block.get("signature", "faux-signature")})
    else:
        start = {"type": "tool_use", "id": block["id"], "name": block["name"], "input": {}}
        raw = block.get("raw_input")
        if raw is None:
            raw = json.dumps(block["input"], separators=(",", ":"), ensure_ascii=False)
        deltas = [{"type": "input_json_delta", "partial_json": part} for part in split_pieces(raw)]
    events = [("content_block_start", {"type": "content_block_start", "index": index, "content_block": start})]
    events += [("content_block_delta", {"type": "content_block_delta", "index": index, "delta": delta})
               for delta in deltas]
    events.append(("content_block_stop", {"type": "content_block_stop", "index": index}))
    return events


def message_events(response, seq, model):
    """Full SSE event sequence for a scripted model turn."""
    usage = response.get("usage", {})
    message = {
        "id": response.get("id", f"msg_faux_{seq:04d}"),
        "type": "message",
        "role": "assistant",
        "model": response.get("model", model),
        "content": [],
        "stop_reason": None,
        "stop_sequence": None,
        "usage": usage_block(usage),
    }
    events = [("message_start", {"type": "message_start", "message": message}),
              ("ping", {"type": "ping"})]
    for index, block in enumerate(response["content"]):
        events += block_events(index, block)
    events.append(("message_delta", {
        "type": "message_delta",
        "delta": {"stop_reason": response.get("stop_reason", "end_turn"), "stop_sequence": None},
        "usage": {"output_tokens": usage.get("output_tokens", 1)},
    }))
    events.append(("message_stop", {"type": "message_stop"}))
    return events


def stream_error_events(response, seq, model):
    """Optional partial turn followed by an in-stream `event: error`."""
    events = []
    if "content" in response:
        partial = message_events({**response, "type": "message"}, seq, model)
        # Keep message_start, ping and the content blocks; drop message_delta and message_stop.
        events = partial[:-2]
    events.append(("error", {"type": "error", "error": response["error"]}))
    return events


def error_body(error_type, message, seq):
    return {"type": "error", "error": {"type": error_type, "message": message},
            "request_id": f"req_faux_{seq:04d}"}


class FauxState:
    """Scripted responses plus the request log, shared by all handler threads."""

    def __init__(self, responses, log_path, chunk_delay_ms, verbose, repeat=False):
        self.responses = responses
        self.log_path = log_path
        self.chunk_delay = chunk_delay_ms / 1000.0
        self.verbose = verbose
        self.repeat = repeat
        self.lock = threading.Lock()
        self.seq = 0
        self.next_response = 0
        # Repeat mode only: cheap counters, read through GET /stats, so a benchmark can check
        # afterwards how much work was served without paying for a request log.
        self.counts = {"requests": 0, "message_requests": 0, "conversations": 0, "exhausted": 0}
        # Truncate once at start so each server run produces a fresh log.
        if log_path:
            open(log_path, "w", encoding="utf-8").close()

    def record(self, entry_builder):
        """Assign a sequence number, pick the next response and log the request atomically."""
        with self.lock:
            self.seq += 1
            seq = self.seq
            entry = entry_builder(seq)
            response = None
            if entry["path"] == "/v1/messages" and entry["method"] == "POST":
                if self.next_response < len(self.responses):
                    response = self.responses[self.next_response]
                    entry["response_index"] = self.next_response
                    self.next_response += 1
                else:
                    entry["response_index"] = None
            if self.log_path:
                with open(self.log_path, "a", encoding="utf-8", newline="\n") as handle:
                    handle.write(json.dumps(entry, ensure_ascii=False) + "\n")
            return seq, response

    def record_repeat(self, is_messages, new_conversation, entry_builder):
        """Repeat mode: like record, but a request that opens a conversation restarts the script,
        and the log entry is only built when --log was given."""
        with self.lock:
            self.seq += 1
            seq = self.seq
            self.counts["requests"] += 1
            response = None
            index = None
            if is_messages:
                self.counts["message_requests"] += 1
                if new_conversation:
                    self.next_response = 0
                    self.counts["conversations"] += 1
                if self.next_response < len(self.responses):
                    index = self.next_response
                    response = self.responses[index]
                    self.next_response += 1
                else:
                    self.counts["exhausted"] += 1
            if self.log_path:
                entry = entry_builder(seq)
                if is_messages:
                    entry["response_index"] = index
                with open(self.log_path, "a", encoding="utf-8", newline="\n") as handle:
                    handle.write(json.dumps(entry, ensure_ascii=False) + "\n")
            return seq, response

    def stats(self):
        with self.lock:
            return {**self.counts, "script_length": len(self.responses)}


def starts_conversation(body):
    """True for the first request of a conversation: its only message is the user's prompt."""
    if not isinstance(body, dict):
        return False
    messages = body.get("messages")
    return (isinstance(messages, list) and len(messages) == 1
            and isinstance(messages[0], dict) and messages[0].get("role") == "user")


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    server_version = "faux-anthropic/1"

    def version_string(self):
        return self.server_version

    @property
    def state(self):
        return self.server.faux_state

    def setup(self):
        # Repeat mode is for timing: send each SSE event at once (TCP_NODELAY), instead of letting
        # Nagle's algorithm hold it back until the client's delayed ACK of the previous one, which
        # costs a client that keeps its connection alive about 40 ms per response.
        if self.server.faux_state.repeat:
            self.disable_nagle_algorithm = True
        super().setup()

    def log_message(self, fmt, *args):
        if self.state.verbose:
            sys.stderr.write("faux: " + (fmt % args) + "\n")

    # ---- request plumbing ----

    def read_body(self):
        if self.headers.get("transfer-encoding", "").lower() == "chunked":
            chunks = []
            while True:
                size = int(self.rfile.readline().split(b";")[0].strip() or b"0", 16)
                if size == 0:
                    self.rfile.readline()
                    break
                chunks.append(self.rfile.read(size))
                self.rfile.readline()
            return b"".join(chunks)
        length = int(self.headers.get("content-length") or 0)
        return self.rfile.read(length) if length else b""

    def log_entry(self, seq, body_bytes):
        split = urlsplit(self.path)
        headers = {name: self.headers.get(name) for name in LOGGED_HEADERS if self.headers.get(name) is not None}
        headers["x-api-key-present"] = self.headers.get("x-api-key") is not None
        headers["authorization-present"] = self.headers.get("authorization") is not None
        # Header names only (sorted, lower case): shows everything the client sends without
        # logging volatile or secret values.
        names = sorted({name.lower() for name in self.headers.keys()})
        entry = {"seq": seq, "method": self.command, "path": split.path, "query": split.query,
                 "headers": headers, "header_names": names}
        try:
            entry["body"] = json.loads(body_bytes.decode("utf-8")) if body_bytes else None
        except (UnicodeDecodeError, json.JSONDecodeError):
            entry["body_raw"] = body_bytes.decode("utf-8", errors="replace")
        return entry

    def send_json(self, status, payload, extra_headers=None):
        data = json.dumps(payload).encode("utf-8")
        self.send_response(status)
        self.send_header("content-type", "application/json")
        self.send_header("content-length", str(len(data)))
        for name, value in (extra_headers or {}).items():
            self.send_header(name, str(value))
        self.end_headers()
        self.wfile.write(data)
        self.wfile.flush()

    def send_sse(self, seq, events):
        """Stream events with chunked transfer encoding so the connection can be reused."""
        self.send_response(200)
        self.send_header("content-type", "text/event-stream")
        self.send_header("cache-control", "no-cache")
        self.send_header("transfer-encoding", "chunked")
        self.send_header("request-id", f"req_faux_{seq:04d}")
        self.end_headers()
        for name, payload in events:
            data = json.dumps(payload, ensure_ascii=False, separators=(",", ":"))
            frame = f"event: {name}\ndata: {data}\n\n".encode("utf-8")
            self.wfile.write(f"{len(frame):x}\r\n".encode("ascii") + frame + b"\r\n")
            self.wfile.flush()
            if self.state.chunk_delay:
                time.sleep(self.state.chunk_delay)
        self.wfile.write(b"0\r\n\r\n")
        self.wfile.flush()

    # ---- verbs ----

    def do_GET(self):
        path = urlsplit(self.path).path
        if path == "/health":
            self.send_json(200, {"status": "ok"})
        elif path == "/stats" and self.state.repeat:
            self.send_json(200, self.state.stats())
        else:
            self.send_json(404, error_body("not_found_error", f"faux server: no route GET {self.path}", 0))

    def do_POST(self):
        body = self.read_body()
        if self.state.repeat:
            self.post_repeat(body)
            return
        seq, response = self.state.record(lambda s: self.log_entry(s, body))
        self.respond(seq, urlsplit(self.path).path, response, lambda: json.loads(body).get("model", ""))

    def post_repeat(self, body):
        """Repeat mode: the body is parsed once, to spot a new conversation and to read the model."""
        path = urlsplit(self.path).path
        parsed = None
        if path == "/v1/messages":
            try:
                parsed = json.loads(body)
            except ValueError:
                parsed = None
        seq, response = self.state.record_repeat(
            path == "/v1/messages", starts_conversation(parsed), lambda s: self.log_entry(s, body))
        self.respond(seq, path, response, lambda: parsed.get("model", ""))

    def respond(self, seq, path, response, model_of):
        """Send the scripted response, or a 404 or 500 when there is none."""
        if path != "/v1/messages":
            self.send_json(404, error_body("not_found_error", f"faux server: no route POST {path}", seq))
            return
        if response is None:
            self.send_json(500, error_body(
                "api_error", f"faux server: script exhausted, request {seq} has no scripted response", seq))
            return
        model = ""
        try:
            model = model_of()
        except (ValueError, AttributeError):
            pass
        kind = response.get("type", "message")
        if kind == "http_error":
            error = response.get("error", {"type": "api_error", "message": "scripted error"})
            payload = {"type": "error", "error": error, "request_id": f"req_faux_{seq:04d}"}
            headers = {"request-id": f"req_faux_{seq:04d}", **response.get("headers", {})}
            self.send_json(response["status"], payload, headers)
        elif kind == "stream_error":
            self.send_sse(seq, stream_error_events(response, seq, model))
        else:
            self.send_sse(seq, message_events(response, seq, model))


def parse_args(argv):
    parser = argparse.ArgumentParser(description="Scripted fake Anthropic Messages server.")
    parser.add_argument("--host", default="127.0.0.1", help="bind address (default 127.0.0.1)")
    parser.add_argument("--port", type=int, default=0, help="port; 0 picks a free one (default 0)")
    parser.add_argument("--scenario", required=True, help="scenario JSON file")
    parser.add_argument("--log", help="JSONL file that receives one record per request")
    parser.add_argument("--chunk-delay-ms", type=float, default=0.0, help="sleep between SSE events")
    parser.add_argument("--verbose", action="store_true", help="print one line per request to stderr")
    parser.add_argument("--repeat", action="store_true",
                        help="restart the script whenever a new conversation starts, and serve "
                             "request counters at GET /stats (for benchmarks)")
    return parser.parse_args(argv)


def main(argv=None):
    args = parse_args(argv)
    try:
        responses = load_responses(args.scenario)
    except (OSError, ValueError, ScenarioError) as exc:
        sys.stderr.write(f"faux: cannot load scenario: {exc}\n")
        return 2
    ThreadingHTTPServer.daemon_threads = True
    server = ThreadingHTTPServer((args.host, args.port), Handler)
    server.faux_state = FauxState(responses, args.log, args.chunk_delay_ms, args.verbose, args.repeat)
    host, port = server.server_address[:2]
    sys.stderr.write(f"listening on {host}:{port}\n")
    sys.stderr.flush()
    try:
        server.serve_forever(poll_interval=0.05)
    except KeyboardInterrupt:
        pass
    finally:
        server.server_close()
    return 0


if __name__ == "__main__":
    sys.exit(main())
