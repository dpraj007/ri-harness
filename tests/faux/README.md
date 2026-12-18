# Faux Anthropic server and Pi goldens

This directory holds a scripted fake Anthropic Messages server and recordings of exactly what the real
Pi CLI sends to it. Ri is tested against the server without a real model, and its requests are
compared with the recordings. The same server and scenarios are used to benchmark Ri against Pi.

| Path | Contents |
|---|---|
| `server.py` | Fake `POST /v1/messages` endpoint. Python 3 standard library only, one file. |
| `scenarios/*.json` | Scripted conversations, each with its prompt, prepared files and expected outcome. |
| `run-pi.sh` | Runs the real Pi in print mode against the server for one scenario (inside the container). |
| `run-all.sh` | Builds the image and regenerates every golden, then checks each one. |
| `Dockerfile` | The recording image: `node:22-bookworm` plus a pinned Pi from npm. |
| `normalize.py` | Replaces volatile, machine-specific text with placeholders. |
| `check.py` | Checks one recorded run against its scenario's `expect` block. |
| `golden/pi/<scenario>/` | What the real Pi did for each scenario. |

## Pi version recorded

`@earendil-works/pi-coding-agent@1.10.0` (the `pi` CLI from earendil-works/pi). It was installed from npm
with `npm install -g --ignore-scripts`, as Pi's README says. The Node version came from the
`node:22-bookworm` image (v22.24.0 at recording time), and the run was on linux/arm64. The bundled
Anthropic SDK reports `x-stainless-package-version: 0.129.0`.

## Run the server alone

```sh
python3 tests/faux/server.py --scenario tests/faux/scenarios/one-tool.json \
    --log /tmp/requests.jsonl --port 0
# stderr: listening on 127.0.0.1:41234
```

| Option | Meaning |
|---|---|
| `--scenario FILE` | Required. Only its `responses` list is used. |
| `--log FILE` | JSONL request log. It is emptied at start-up. |
| `--port N` | `0` (the default) picks a free port. The chosen port is printed. |
| `--host H` | Default `127.0.0.1`. |
| `--chunk-delay-ms N` | Sleep between SSE events. The default is 0. |
| `--verbose` | One stderr line per request. Off by default so benchmarks are not slowed down. |
| `--repeat` | Serve the script again for every new conversation, for benchmarks. See below. |

Routes:

- `POST /v1/messages`: any query string, such as the SDK's `?beta=true`, is ignored. Each request takes
  the next scripted response in order. Once the script runs out, the server returns HTTP 500 with an
  Anthropic-shaped `api_error`, so a runaway loop shows up. Pi treats 500 as retryable: it retries
  three times with 2 s, 4 s and 8 s back-off. An exhausted script therefore shows up as 3 extra
  requests and about 14 s before Pi exits 1 (checked with an empty script).
- `GET /health`: returns 200 `{"status": "ok"}`.
- Anything else: 404. It is still logged, so unexpected calls show up.

With `--repeat`, one server process serves many consecutive runs of the same scenario (this is how
`bench/run.sh` uses it):

- A `POST /v1/messages` whose `messages` holds a single user message opens a new conversation, and the
  script starts again from its first response. Within a conversation, responses are taken in order as
  usual, so a run that sends too many requests still gets the HTTP 500 above.
- Runs must not overlap: there is one script position, not one per client.
- `GET /stats` returns counters since start-up: `requests`, `message_requests`, `conversations`,
  `exhausted` (requests answered with the 500) and `script_length`. A benchmark compares them with
  runs × expected requests afterwards.
- Nothing is logged unless `--log` is also given, so the server does as little work per request as
  possible.
- Connections use `TCP_NODELAY`. The server writes each SSE event separately; with Nagle's algorithm
  a client that keeps its connection alive (Pi does) waits for its own delayed ACK, about 40 ms, on
  every response, while a client that opens a new connection per request mostly does not. That is
  an artefact of the fake server, not harness work, so a benchmark must not include it.
- Without `--repeat` the server behaves exactly as described here and `/stats` is a 404.

How the server behaves:

- The server is threaded, speaks HTTP/1.1 with keep-alive, and streams SSE with chunked transfer
  encoding.
- Each request gets a sequence number and the next response under one lock. The pair is logged right
  away.
- A model turn is streamed as:
  1. `message_start`, then `ping`
  2. for each block, `content_block_start`, its deltas and `content_block_stop`
  3. `message_delta`, carrying `stop_reason` and `output_tokens`
  4. `message_stop`
- Each event is written as an `event:` line and a compact JSON `data:` line.
- Text, thinking and tool-input JSON are each split into up to three deltas (`text_delta`,
  `thinking_delta`, `input_json_delta`). A thinking block ends with a `signature_delta`.

Each log line is one JSON object:

```json
{"seq": 1, "method": "POST", "path": "/v1/messages", "query": "beta=true",
 "headers": {"content-type": "...", "anthropic-version": "...", "user-agent": "...",
             "x-api-key-present": true, "authorization-present": false},
 "header_names": ["accept", "..."],
 "body": {"model": "...", "...": "..."},
 "response_index": 0}
```

- The logged headers are `content-type`, `anthropic-version`, `anthropic-beta` (only when sent) and
  `user-agent`.
- API keys are never logged, only whether `x-api-key` or `authorization` was present.
- `header_names` lists every header name the client sent, without values.
- `body` is the parsed JSON with its key order kept. If the body is not JSON, it is logged as
  `body_raw`.
- `response_index` is `null` when the script was exhausted.

## Scenario format

```json
{
  "name": "one-tool",
  "description": "What the scenario exercises.",
  "prompt": "The prompt passed to the harness as its single message.",
  "files": {"relative/path.txt": "content created in the working directory before the run"},
  "responses": [ "...one entry per expected request, in order..." ],
  "expect": {
    "requests": 2,
    "exit_code": 0,
    "stdout": "exact expected stdout\n",
    "stderr_contains": "optional substring",
    "files": {"path": "exact expected content after the run"},
    "files_absent": ["path that must not exist after the run"]
  }
}
```

A `responses` entry is one of the following:

- **A model turn.** `type` is `"message"`, which is also the default:
  ```json
  {"type": "message",
   "content": [
     {"type": "thinking", "thinking": "...", "signature": "..."},
     {"type": "text", "text": "..."},
     {"type": "tool_use", "id": "toolu_faux_01", "name": "bash", "input": {"command": "ls"}}
   ],
   "stop_reason": "tool_use",
   "usage": {"input_tokens": 1200, "output_tokens": 30}}
  ```
  - `stop_reason` is `end_turn`, `tool_use` or `max_tokens`. Anything else is passed through as is.
  - `usage` may also carry `cache_creation_input_tokens` and `cache_read_input_tokens`.
  - `id` and `model` are optional. They default to `msg_faux_<seq>` and the request's `model`.
  - A `tool_use` block may set `raw_input` (a string) to stream malformed JSON instead of `input`.
- **An HTTP error:**
  ```json
  {"type": "http_error", "status": 400,
   "error": {"type": "invalid_request_error", "message": "..."}, "headers": {"retry-after": "1"}}
  ```
  The body is Anthropic's shape, `{"type":"error","error":{...},"request_id":"req_faux_<seq>"}`.
- **An in-stream error:**
  ```json
  {"type": "stream_error", "content": [...optional partial blocks...], "error": {"type": "...", "message": "..."}}
  ```
  The partial blocks are streamed first, then `event: error`. No `message_delta` or `message_stop`
  follows.

### Scenarios and recorded request counts

| Scenario | What it covers | Requests | Exit |
|---|---|---|---|
| `plain-answer` | One text turn | 1 | 0 |
| `one-tool` | Text plus a `bash` call (`echo hello-from-tool`), then an answer | 2 | 0 |
| `multi-tool` | One turn with a `read` and a `bash` call, then an answer | 2 | 0 |
| `edit-flow` | `write`, `read`, `edit` (two `edits[]`), `bash cat`, then an answer. Final file: `goodbye world\nlast line\n` | 5 | 0 |
| `tool-error` | A `read` of a missing file, an `edit` whose oldText does not match, and `bash` exiting 3, all in one turn | 2 | 0 |
| `length-stop` | Text plus `write` with `stop_reason: max_tokens`, then a normal turn | 2 | 0 |
| `provider-error` | HTTP 400 `invalid_request_error` | 1 | 1 |
| `stream-error` | Partial text, then an in-stream `event: error` (`invalid_request_error`) | 1 | 1 |
| `loop-20` | Benchmark: 20 turns of one cheap call each (bash, read, write, edit), then an answer | 21 | 0 |

## Regenerate the goldens

You need Docker; native arm64 and amd64 both work. Run this from the repository root:

```sh
bash tests/faux/run-all.sh                  # every scenario, into tests/faux/golden/pi/
bash tests/faux/run-all.sh one-tool         # just one
bash tests/faux/run-all.sh --out /tmp/again # elsewhere, then: diff -r tests/faux/golden/pi /tmp/again
```

`run-all.sh` does four things:

1. It builds `ri-faux-pi:1.10.0` from the `Dockerfile`.
2. It starts one container with `--network none`, so only loopback works and nothing can reach a real
   API or pi.dev. The directory is mounted read-only at `/faux`, and the output directory is mounted
   at `/out`.
3. For each scenario, it deletes the old golden and runs `run-pi.sh`.
4. It runs `check.py`, which checks the request count, the exact stdout, the exit code, `stderr_contains`
   and the expected and absent files.

The script fails if any check fails.

To run one scenario by hand inside the image:

```sh
docker run --rm --network none -v "$PWD/tests/faux:/faux:ro" ri-faux-pi:1.10.0 \
  bash /faux/run-pi.sh /faux/scenarios/one-tool.json /tmp/out
```

### What `run-pi.sh` sets up, and why

Every run gets a fresh `mktemp -d` scratch directory. It holds `work/` (Pi's cwd and the scenario's
files), `agent/` (Pi's agent dir) and `home/` (an empty `HOME`).

The script writes `agent/models.json`:

```json
{"providers": {"anthropic": {
  "baseUrl": "http://127.0.0.1:<PORT>", "api": "anthropic-messages",
  "models": [{"id": "claude-faux-1", "name": "Claude Faux 1", "reasoning": true,
              "input": ["text", "image"], "contextWindow": 200000, "maxTokens": 32000,
              "cost": {"input": 0, "output": 0, "cacheRead": 0, "cacheWrite": 0}}]}}}
```

- `baseUrl` on the built-in `anthropic` provider redirects it. This is Pi's documented proxy recipe in
  `docs/models.md`. The Anthropic SDK appends `/v1/messages?beta=true`.
- A custom model id is used because Pi's bundled catalog entry for the default model,
  `claude-opus-5-5`, has `thinkingLevelMap.off: null`. Thinking cannot be switched off for it. The
  entry also carries compat flags that add strict tools, mid-conversation effort messages and adaptive
  thinking. A model defined only in `models.json` keeps the request on the generic
  `anthropic-messages` path, and the bundled catalog cannot change it.
- `reasoning: true` with `--thinking off` makes Pi send `"thinking": {"type": "disabled"}`, as it does
  for a real Claude model with thinking off. There is no budget, so the request stays deterministic.
- `input` includes `"image"` so the `read` tool description matches a real Claude model.

Pi is started with `env -i`, so only these variables reach it:

| Variable | Why |
|---|---|
| `PI_CODING_AGENT_DIR=<scratch>/agent` | An isolated agent dir: no user settings, auth, extensions or models. Pi writes `auth.json` and `models-store.json` there. |
| `ANTHROPIC_API_KEY=faux-dummy-key` | A dummy key sent the ordinary way, as `x-api-key`. It must not contain `sk-ant-oat`, which would switch Pi to OAuth. |
| `PI_OFFLINE=1` | No start-up network operations, such as a catalog refresh or an update check. |
| `HOME=<scratch>/home` | Nothing under `~/.pi` or `~/.agents` is found. |
| `PATH`, `LANG=C.UTF-8`, `TZ=UTC` | Fixed tool environment. |

Pi is run with these flags:

| Flag | Why |
|---|---|
| `-p` | Print mode. |
| `--no-session` | No session file is written. |
| `-nc` | No AGENTS.md or CLAUDE.md discovery, so the system prompt has no `<project_context>`. |
| `--no-mcp`, `--no-extensions`, `--no-skills`, `--no-prompt-templates`, `--no-themes` | Only the four built-in tools and the stock prompt. |
| `--no-approve` | Project-local `.pi` files are ignored. |
| `--offline` | The same as `PI_OFFLINE=1`. |
| `--model anthropic/claude-faux-1 --thinking off` | The faux model, with thinking off. |
| `-- "<prompt>"` | The prompt, after `--` so it cannot be read as an option. |

stdin is `/dev/null`, because print mode prepends any piped stdin to the prompt. Pi is also wrapped in
`timeout 120`.

### Normalisation rules

`normalize.py` makes literal text replacements on the raw files. Nothing else is re-serialised, so the
golden bytes are exactly what Pi sent apart from these replacements:

| Volatile text | Placeholder |
|---|---|
| The temporary working directory, for example in the system prompt's `<cwd>` and in error messages | `<WORKDIR>` |
| The temporary agent dir | `<AGENT_DIR>` |
| The temporary HOME | `<HOME>` |
| The scratch directory, if it appears anywhere else | `<SCRATCH>` |
| Pi's install directory, in the system prompt's `<docs>` section | `<PI_PACKAGE_DIR>` |
| The server port, as `127.0.0.1:<port>` | `127.0.0.1:<PORT>` |
| The Node version and CPU architecture in the User-Agent | `node/<NODE_VERSION>; <ARCH>` |
| Spill files for truncated bash output, `pi-bash-<16 hex>.log` | `pi-bash-<HEX>.log` |

The request bodies have no timestamps, session ids or random ids, because the tool-call ids come from
the script. Two back-to-back runs of `run-all.sh` gave byte-identical goldens.

Each golden directory holds:

- `requests.jsonl`: the server log, one line per request
- `stdout.txt`
- `stderr.txt`
- `exit_code.txt`
- `workdir_after.json`: every file left in the working directory, as path → content

## What Pi actually sends

These are Pi 1.10.0 requests with thinking off and the `models.json` above. Line *n* below means line
*n* of that scenario's `requests.jsonl`.

### Endpoint and headers

- Every request is `POST /v1/messages?beta=true`. The query comes from the SDK's beta client.
- The values below come from a one-off dump of all headers. `header_names` in every golden shows the
  same set of names.

| Header | Value |
|---|---|
| `x-api-key` | The key |
| `anthropic-version` | `2023-06-01` |
| `content-type` | `application/json` |
| `accept` | `application/json`, even though the response is SSE |
| `anthropic-dangerous-direct-browser-access` | `true` |
| `user-agent` | `pi/1.10.0 (linux; node/v22.24.0; arm64)` |
| `x-stainless-*` | `lang=js`, `package-version=0.129.0`, `os=Linux`, `arch=arm64`, `runtime=node`, `runtime-version=v22.24.0`, `retry-count=0`, `timeout=300` |
| Others | `accept-language: *`, `sec-fetch-mode: cors`, `accept-encoding: gzip, deflate`, `connection: keep-alive` |

- No `anthropic-beta` header is sent at all with thinking off. Tools use per-tool
  `eager_input_streaming` instead of the fine-grained-tool-streaming beta.
- There is no `authorization` header.

### Body

- The top-level fields appear in this order: `model`, `messages`, `max_tokens`, `stream`, `system`,
  `tools`, `thinking`.
- `max_tokens` is the model's `maxTokens` (32000 here). Pi's default for a custom model is 16384.
- `stream` is `true`.
- `thinking` is `{"type": "disabled"}`.
- There is no `temperature`, `metadata`, `tool_choice`, `output_config` or `strict`.

### System prompt

The system prompt is one text block with `cache_control: {"type": "ephemeral"}`. Its sections are
joined with blank lines (see `plain-answer` line 1):

1. The preamble: `You are a coding assistant running inside pi, ...`
2. `<tools>`: one line per tool, then `Additional tools may be available.`
3. `<rules>`: 8 rules.
4. `<docs>`: the absolute paths to Pi's README, docs and examples, now `<PI_PACKAGE_DIR>`, plus a
   topic → doc map.
5. `<model>`: `You are powered by the model Claude Faux 1 (id: claude-faux-1, provider: anthropic).`
6. `<cwd>`: `<WORKDIR>`

There is no date. With `-nc` there is no `<project_context>`.

### Tools

There are four tools, in the order `read`, `bash`, `edit`, `write`. Each has `name`, `description`,
`input_schema` and `eager_input_streaming: true`. Only the last tool, `write`, carries
`cache_control: {"type": "ephemeral"}`.

### Where cache_control appears

`cache_control` appears exactly three times per request:

- on the system block
- on the last tool
- on the last content block of the last user message

Earlier user messages lose their marker. Compare `one-tool` line 1 with line 2: line 1 has the marker on
the prompt's text block, and line 2 has it only on the `tool_result`.

### Messages

- The prompt is sent as a block array, `[{"type": "text", "text": ..., "cache_control": ...}]`, never
  as a plain string.
- Assistant turns are replayed with their text, `tool_use` and thinking blocks in their original
  order. A thinking block keeps its `signature` even with thinking off.

### Tool results

All results of one assistant turn are merged into one `user` message. They are in the order the calls
were issued, and each looks like
`{"type": "tool_result", "tool_use_id", "content": "<string>", "is_error": <bool>}`. `is_error` is
always present. See `multi-tool` line 2 and `tool-error` line 2.

Examples of the content strings:

| Case | Content | Where |
|---|---|---|
| bash output | Kept verbatim with its trailing newline: `"hello-from-tool\n"` | `one-tool` line 2 |
| bash non-zero exit | `"checking\n\n\nCommand exited with code 3"`, with `is_error: true` | `tool-error` line 2 |
| read of a missing file | The raw Node error with an absolute path: `"ENOENT: no such file or directory, access '<WORKDIR>/missing.txt'"` | `tool-error` line 2 |
| edit with no match (one-element `edits[]`) | The single-edit wording: `"Could not find the exact text in config.txt. The old text must match exactly including all whitespace and newlines."` | `tool-error` line 2 |
| edit success | `"Successfully replaced 2 block(s) in notes.txt."` | `edit-flow` line 4 |
| write success | `"Successfully wrote to notes.txt"`, with no full stop | `edit-flow` line 2 |
| read with a limit | `"two\n\n[2 more lines in file. Use offset=3 to continue.]"`. The trailing newline counts as an extra line. | `loop-20` line 13 |
| length stop | The text and `tool_use` are replayed. The result is `Tool call "write" was not executed: the response hit the output token limit, so its arguments may be truncated. Re-issue the tool call with complete arguments.` with `is_error: true`. | `length-stop` line 2 |

### Errors

- **HTTP 400.** There is no retry and exactly one request is made. Exit code 1, empty stdout, and
  stderr is `400 <response body JSON>` (`provider-error/stderr.txt`).
- **In-stream `event: error`.** Exit code 1, empty stdout (the partial text is not printed), and
  stderr is the error event's JSON (`stream-error/stderr.txt`).
