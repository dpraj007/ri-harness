# Pi behavioural spec (reference for the Ri port)

Derived by reading the MIT-licensed earendil-works/pi repository; all quoted strings, schemas and constants are Pi's.

I've built the spec below from the shallow clone of earendil-works/pi. All paths are relative to the root of the earendil-works/pi repository. I read the repo and ran nothing from it.

The checkout is a recent pi (`claude-opus-5-5` is Anthropic's default model). It differs from older pi write-ups in four ways that matter for a port:
- The edit tool takes an `edits[]` array.
- The transcript carries `system`-role messages with `sections`, `toolsAdded` and `toolsRemoved`.
- MCP support is built in.
- The system prompt contains no date.

Two areas come partly from two helper agents I ran in parallel, one on the provider wire format and one on the tests and session format. Their main claims match the source I read myself, but I did not re-read every line they cite.

---

## 1. What pi is

**Stated philosophy** (`README.md`, `packages/coding-agent/README.md`):
- "Pi is a minimal, extensible agent harness that you can make your own."
- "Pi ships with powerful defaults but skips features like sub-agents and plan mode. Ask Pi to build what you want, or install a package that does it your way."
- "Pi does not include a built-in permission system for restricting filesystem, process, network, or credential access."

**MCP is no longer left out.** This checkout ships `packages/mcp`, a `builtin:mcp` extension, `docs/mcp.md` and a `pi mcp …` command. You can switch it off with `--no-mcp`.

**Features:** interactive TUI, print mode, JSON mode, RPC mode, the TypeScript SDK, extensions, skills, prompt templates, themes, "Pi packages" distributed via npm or git, JSONL session trees with compaction, and branch summaries. `docs/how-pi-works.md` is a one-page overview.

**Package map** (`packages/*/package.json`):

| Package | What it is |
|---|---|
| `ai` | Unified multi-provider LLM API: streaming, model catalog, OAuth |
| `agent` | Agent runtime: the loop, tool execution, steering and follow-up queues |
| `coding-agent` | The `pi` CLI: tools, sessions, modes, system prompt |
| `tui` | Differential-rendering terminal UI library |
| `schema` | JSON Schema validation without eval (used to validate tool arguments, with coercion) |
| `mcp` | Standalone MCP client |
| `codemode` | Sandboxed JavaScript (QuickJS) whose only capability is calling injected tools |
| `durable` | Durable conversation, task and document runtime |
| `env` | Remote execution environments (SSH daemon) for Durable |
| `chord` | Object runtime for apps across processes |
| `telemetry` | Vendor-neutral telemetry contracts |
| `evals` | Behavioural evals (vitest-evals) |

## 2. The agent loop (`packages/agent/src/agent-loop.ts`, `agent.ts`)

```
runAgentLoop(prompts, ctx, cfg):
  msgs = declareToolChanges(ctx, prompts)   # may insert a system msg with toolsAdded/Removed
  emit agent_start; emit turn_start
  for m in msgs: emit message_start(m); emit message_end(m); append to ctx and new
  runLoop()

runLoop():
  pending = getSteeringMessages()
  loop:                                     # outer loop: follow-ups
    hasMoreToolCalls = true
    while hasMoreToolCalls or pending:      # inner loop: turns
      if a previous turn completed:
        prepareNextTurn hook (compaction, model change)
        if pending is empty: pending = getSteeringMessages()
        emit turn_start
      for m in pending: emit message_start/message_end; append; pending = []
      prepareRequest hook
      asst = streamAssistantResponse()
          # transformContext -> convertToLlm -> stream
          # emits message_start on provider "start", message_update per delta,
          # message_end on done/error
      append asst
      if asst.stopReason in {error, aborted}:
        emit turn_end(asst, []); emit agent_end; return      # no tools run
      calls = asst.content where type == toolCall
      if calls:
        if asst.stopReason == "length":
          every call fails with an error result (text below)
        else:
          executeToolCalls()
        append the tool results in the order the calls were issued
        hasMoreToolCalls = not (every result has terminate == true)
      else:
        hasMoreToolCalls = false
      emit turn_end(asst, results)
      pending = getSteeringMessages()       # steering enters only after the whole tool batch
    followUps = getFollowUpMessages()
    if followUps: pending = followUps; continue
    break
  emit agent_end(newMessages)
```

**Tool execution** defaults to parallel (`toolExecution ?? "parallel"`). It becomes sequential if the config says `"sequential"` or any called tool has `executionMode: "sequential"`.

In parallel mode, for each call in issue order:
1. Emit `tool_execution_start`.
2. Prepare the call. Preparation is sequential, in order, before any execution.
3. Execute all prepared calls concurrently.
4. Each call's `tool_execution_end` fires as it completes, so ends arrive in completion order.
5. Then emit `message_start` / `message_end` for each `toolResult`, in the order the calls were issued.

`agent-loop.test.ts` asserts this: end events `["tool-2","tool-1"]`, results `["tool-1","tool-2"]`.

**Preparation** (`prepareToolCall`), in this order:
- If the signal is aborted, the result is `"Operation aborted"`.
- If the tool is unknown, the result is `` `Tool ${name} not found` ``.
- `tool.prepareArguments` runs. Edit uses it to normalise its input.
- `validateToolArguments` (`packages/ai/src/utils/validation.ts`) runs:
  - If the call has `argumentsError` (the JSON was malformed): `` `Invalid arguments for tool "${name}": ${argumentsError}` ``.
  - Schema validation coerces values: `"42"` becomes a number, a single value becomes an array, `null` becomes an omitted optional.
  - Validation failure: `` `Validation failed for tool "${name}":\n  - ${path}: ${msg}\n\nReceived arguments:\n${JSON.stringify(args,null,2)}` ``.
- The `beforeToolCall` hook may block the call. The default reason is `"Tool execution was blocked"`.

**Errors.** Any throw, from preparation or from `execute`, becomes `{content:[{type:"text",text:err.message}], details:{}}` with `isError:true`. A tool can also return `isError:true` itself; bash does this for a non-zero exit.

**Length stop** — every call in the message fails with:

> `Tool call "${name}" was not executed: the response hit the output token limit, so its arguments may be truncated. Re-issue the tool call with complete arguments.`

The loop then continues.

**Tool result message:**
```
{role:"toolResult", toolCallId, toolName, content, details, usage, isError, durationMs?, timestamp}
```

**Abort.** One `AbortController` per run, passed to the provider stream and to every tool.
- An aborted stream ends with `stopReason:"aborted"`, and the loop ends.
- Calls not yet started get the result `"Operation aborted"`, so every tool call still gets a result.
- If the run itself throws, `Agent.handleRunFailure` emits a synthetic assistant message with `stopReason "error"` or `"aborted"`, then `turn_end` and `agent_end`.
- On replay, assistant messages with `error` or `aborted` are dropped, and orphaned tool calls get a synthetic `"No result provided"` result with `isError:true` (`packages/ai/src/api/transform-messages.ts:179-256`).

**Queues.**
- `steer()` delivers after the current turn's tool batch. `followUp()` delivers only when the agent would otherwise stop.
- Both queues default to `"one-at-a-time"`: drain returns one message per poll. `"all"` drains everything.
- `prompt()` while a run is active throws: "Agent is already processing a prompt. Use steer() or followUp()…".

**Max turns:** none. No `maxTurns` or iteration cap exists in agent, coding-agent or ai.

**Session-level retry** (coding-agent `AgentSession`, `src/core/agent-session.ts:3989-4075`, `settings-defaults.ts`):
- An `error` stop is retried when its message matches `RETRYABLE_PROVIDER_ERROR_PATTERN` (`packages/ai/src/utils/retry.ts:44`). The pattern covers "overloaded", rate limits, 429/500/502/503/504/520/524/525, "api_error" and similar.
- Settings: `maxRetries:3`, `baseDelayMs:2000`. Delay is `base * 2^(attempt-1)`, capped at 60000 ms.
- A context overflow is not retried. It triggers compaction and then a single retry.

## 3. Built-in tools (`packages/coding-agent/src/core/tools/`)

The default active set is `["read","bash","edit","write"]` (`settings-manager.ts:87`). `grep`, `find`, `ls` and `powershell` are opt-in.

The schemas below are the TypeBox definitions rendered as standard JSON Schema: `required` lists only the non-optional fields, and there is no `additionalProperties`.

**Truncation constants** (`truncate.ts`):
```ts
export const DEFAULT_MAX_LINES = 2000;
export const DEFAULT_MAX_BYTES = 50 * 1024; // 50KB
export const GREP_MAX_LINE_LENGTH = 500; // Max chars per grep match line
```

`formatSize` gives `${b}B` under 1024 bytes, `${(b/1024).toFixed(1)}KB` under 1 MB, and `MB` above that.

**`truncateHead`** never returns a partial line. If the first line alone exceeds the byte limit, it returns empty content with `firstLineExceedsLimit`. Bytes are counted as the line's bytes plus 1 for each newline after the first line.

**`truncateTail`** works backwards from the end. It may return the tail of a single over-long line, and then sets `lastLinePartial`. It cuts on a UTF-8 boundary.

Line counting: `split("\n")`, dropping the final empty element when the text ends in `"\n"`.

### read

Description:

> "Read the contents of a file. Supports text files and images (jpg, png, gif, webp, bmp). Images are sent as attachments. For text files, output is truncated to 2000 lines or 50KB (whichever is hit first). Use offset/limit for large files. When you need the full file, continue with offset until complete."

```json
{"type":"object","properties":{
 "path":{"type":"string","description":"Path to the file to read (relative or absolute)"},
 "offset":{"type":"number","description":"Line number to start reading from (1-indexed)"},
 "limit":{"type":"number","description":"Maximum number of lines to read"}},
 "required":["path"]}
```

Behaviour:
- The path expands `~`, accepts `file://`, and resolves against the cwd.
- Image type is detected from magic bytes, not the extension. An image is returned as `[{text:"Read image file <path> [<mime>]"},{type:"image",data:base64,mimeType}]`, resized by default, with BMP converted to PNG.
- Text is decoded as UTF-8. `startLine = offset ? max(0, offset-1) : 0`. The file's line count is `split("\n").length`, so a trailing newline counts as one extra line.
- Selected lines go through `truncateHead`. The notices are:
  - Offset out of range: error `` `Offset ${offset} is beyond end of file (${totalFileLines} lines total)` ``.
  - First line too large: `[Line ${n} is ${size}, exceeds 50.0KB limit. Use bash: sed -n '${n}p' ${path} | head -c 51200]`
  - Truncated by lines: `\n\n[Showing lines ${a}-${b} of ${total}. Use offset=${b+1} to continue.]`
  - Truncated by bytes: `\n\n[Showing lines ${a}-${b} of ${total} (50.0KB limit). Use offset=${b+1} to continue.]`
  - The user's limit stopped early: `\n\n[${remaining} more lines in file. Use offset=${next} to continue.]`
- Content is not line-numbered.

### write

Description:

> "Write content to a file. Creates the file if it doesn't exist, overwrites if it does. Automatically creates parent directories."

```json
{"type":"object","properties":{
 "path":{"type":"string","description":"Path to the file to write (relative or absolute)"},
 "content":{"type":"string","description":"Content to write to the file"}},
 "required":["path","content"]}
```

Behaviour:
- Runs `mkdir -p` on the parent directory, then writes UTF-8.
- Result: `` `Successfully wrote to ${path}` ``.
- Writes and edits to the same file are serialised per real path (`file-mutation-queue.ts`).

### edit

Description:

> "Edit a single file using exact text replacement. Every edits[].oldText must match a unique, non-overlapping region of the original file. If two changes affect the same block or nearby lines, merge them into one edit instead of emitting overlapping edits. Do not include large unchanged regions just to connect distant changes."

```json
{"type":"object","properties":{
 "path":{"type":"string","description":"Path to the file to edit (relative or absolute)"},
 "edits":{"type":"array","description":"One or more targeted replacements. Each edit is matched against the original file, not incrementally. Do not include overlapping or nested edits. If two changes touch the same block or nearby lines, merge them into one edit instead.",
  "items":{"type":"object","properties":{
   "oldText":{"type":"string","description":"Exact text for one targeted replacement. It must be unique in the original file and must not overlap with any other edits[].oldText in the same call."},
   "newText":{"type":"string","description":"Replacement text for this targeted edit."}},
   "required":["oldText","newText"]}}},
 "required":["path","edits"]}
```

Algorithm (`edit.ts`, `edit-diff.ts`):
1. **Normalise the arguments** (`prepareEditArguments`). `edits` sent as a JSON string is parsed. A single object becomes a one-element array. A legacy top-level `oldText`/`newText` is appended to `edits`. Empty `edits` fails with "Edit tool input is invalid. edits must contain at least one replacement."
2. **Check the file** for read and write access. Failure: `` `Could not edit file: ${path}. Error code: ${code}.` ``.
3. **Read and normalise.** Read as UTF-8, strip a leading `\uFEFF` BOM and remember it, then normalise to LF (CRLF and lone CR become `\n`). Normalise each `oldText` and `newText` the same way.
4. **Check for empty oldText.**
5. **Match.** Exact `indexOf` first. If any edit needs fuzzy matching, every edit is matched against the fuzzy-normalised content. Fuzzy normalisation is:
   - NFKC
   - trailing whitespace stripped per line
   - `[\u2018\u2019\u201A\u201B]` become `'`
   - `[\u201C-\u201F]` become `"`
   - `[\u2010-\u2015\u2212]` become `-`
   - `[\u00A0\u2002-\u200A\u202F\u205F\u3000]` become a space
6. **Uniqueness.** Occurrences are counted in the fuzzy-normalised text. More than one is an error.
7. **Overlap.** Edits are sorted by position; overlapping edits are an error.
8. **Apply.** Replacements are applied in reverse. After a fuzzy match, each replacement is widened to whole lines, so untouched lines keep their original bytes. Identical output is an error.
9. **Write back.** Replacements are spliced into the original text, so untouched lines keep CRLF. Line breaks inside `newText` take the line ending of the line being replaced. The BOM is re-prepended.
10. **Result:** `` `Successfully replaced ${edits.length} block(s) in ${path}.` ``. `details` holds `{diff, patch}`, which the model does not see.

There is no partial apply: if any edit fails, the file is left unchanged.

Error texts, verbatim (the single-edit form comes first, then the multi-edit form):
- `Could not find the exact text in ${path}. The old text must match exactly including all whitespace and newlines.`
- `Could not find edits[${i}] in ${path}. The oldText must match exactly including all whitespace and newlines.`
- `Found ${n} occurrences of the text in ${path}. The text must be unique. Please provide more context to make it unique.`
- `Found ${n} occurrences of edits[${i}] in ${path}. Each oldText must be unique. Please provide more context to make it unique.`
- `oldText must not be empty in ${path}.` / `edits[${i}].oldText must not be empty in ${path}.`
- `edits[${a}] and edits[${b}] overlap in ${path}. Merge them into one edit or target disjoint regions.`
- `No changes made to ${path}. The replacement produced identical content. This might indicate an issue with special characters or the text not existing as expected.` / multi-edit: `No changes made to ${path}. The replacements produced identical content.`

### bash

Description:

> "Execute a bash command in the current working directory. Returns stdout and stderr. Output is truncated to last 2000 lines or 50KB (whichever is hit first). If truncated, full output is saved to a temp file. Optionally provide a timeout in seconds."

```json
{"type":"object","properties":{
 "command":{"type":"string","description":"Shell command to execute"},
 "timeout":{"type":"number","description":"Timeout in seconds (optional, no default timeout)"}},
 "required":["command"]}
```

Behaviour (`bash.ts`, `utils/shell.ts`):

**Spawning**
- The shell is `/bin/bash`, else `bash` on PATH, else `sh`, invoked as `[shell, "-c", command]`.
- The child is `detached` (its own process group). Stdin is ignored. Stdout and stderr are both piped into one stream in arrival order.
- The environment is the process environment with pi's bin dir prepended to PATH, plus `PI_SESSION_ID`, `PI_SESSION_FILE`, `PI_PROVIDER`, `PI_MODEL` and `PI_REASONING_LEVEL`.
- If the cwd is missing: `Working directory does not exist: ${cwd}\nCannot execute bash commands.`

**Timeout and abort**
- `timeout` is in seconds with no default. It must be finite and positive, up to 2147483.647 s.
- On timeout or abort, pi sends `SIGKILL` to `-pid` (the whole group), falling back to `pid`.
- A signal-killed shell reports exit code `128 + signal number`.

**Output and truncation**
- Output is decoded as streaming UTF-8 and tail-truncated (`truncateTail` via `output-accumulator.ts`).
- Once total output exceeds 50KB or 2000 lines, the raw bytes are also streamed to `${tmpdir}/pi-bash-<16 hex>.log` with mode 0600.
- Empty output is shown as `(no output)`.
- Truncation notices:
  - By lines: `\n\n[Showing lines ${s}-${e} of ${total}. Full output: ${path}]`
  - By bytes: `\n\n[Showing lines ${s}-${e} of ${total} (50.0KB limit). Full output: ${path}]`
  - Partial last line: `\n\n[Showing last ${size} of line ${s} (line is ${size}). Full output: ${path}]`
  - If the file could not be saved, `Full output: <path>` is replaced by `Could not save the full output: <err>`.

**Status text and errors**
- The status is appended as `text ? text+"\n\n"+status : status`.
- Exit code ≠ 0: `isError:true`, status `Command exited with code ${code}`. For example, `echo out; exit 3` gives exactly `"out\n\n\nCommand exited with code 3"`.
- The following are thrown, so they also become `isError` results:
  - `Command timed out after ${n} seconds`. If the shell itself had already exited, pi adds: `. The shell exited with code X after Y seconds, but background processes it started kept writing output until the timeout.`
  - `Command aborted`
  - `Command terminated without an exit code`

### grep / find / ls (opt-in)

Each truncates to 50KB as well as to its own item limit.

**grep** uses ripgrep and downloads `rg` if it is missing. Description:

> "Search file contents for a pattern. Returns matching lines with file paths and line numbers. Respects .gitignore. Output is truncated to 100 matches or 50KB (whichever is hit first). Long lines are truncated to 500 chars."

Parameters: `pattern` (required), and optional `path`, `glob`, `ignoreCase`, `literal`, `context`, `limit` (default 100). The full schema is in `grep.ts:20-37`.

**find** uses `fd`. Description:

> "Search for files by glob pattern. Returns matching file paths relative to the search directory. Respects .gitignore. Output is truncated to 1000 results or 50KB (whichever is hit first)."

Parameters: `pattern`, optional `path`, `limit` (default 1000).

**ls** description:

> "List directory contents. Returns entries sorted alphabetically, with '/' suffix for directories. Includes dotfiles. Output is truncated to 500 entries or 50KB (whichever is hit first)."

Parameters: optional `path`, optional `limit` (default 500).

## 4. System prompt (`packages/coding-agent/src/core/system-prompt.ts`)

The prompt is built as named sections. Every section except `preamble` is wrapped as `<name>\n…\n</name>`. The sections are joined with `"\n\n"` (`getSystemMessageText`, `packages/ai/src/utils/text.ts:15`).

Section order:
`preamble`, `tools`, `rules`, `docs`, `addendum` (from `--append-system-prompt` / `APPEND_SYSTEM.md`), `project_context`, `skills`, `model`, `cwd`, then any custom sections.

`--system-prompt` or `SYSTEM.md` replaces only `preamble`; the `tools`, `rules` and `docs` sections are dropped when that happens.

Rendered for the default four tools:

```
You are a coding assistant running inside pi, a coding agent harness. Help users inspect files, run commands, and modify code.

<tools>
- read: Read file contents
- bash: Execute bash commands (ls, grep, find, etc.)
- edit: Make precise file edits with exact text replacement, including multiple disjoint edits in one call
- write: Create or overwrite files

Additional tools may be available.
</tools>

<rules>
- Use bash for file operations like ls, rg, find
- Use read to examine files instead of cat or sed.
- You can inspect PI_* environment variables for current model and session details.
- Use edit for targeted changes. Batch changes to one file in a single call.
- Each edits[].oldText must exactly and uniquely match the original file. Keep matches short and non-overlapping; merge nearby changes without including large unchanged regions.
- Use write only for new files or complete rewrites.
- Be concise in your responses
- Show file paths clearly when working with files
</rules>

<docs>
Pi documentation (read only when the user asks about the harness itself, ...)   [verbatim at system-prompt.ts:170-177, with install paths]
</docs>

<project_context>
Project-specific instructions and guidelines:

<project_instructions path="/abs/path/AGENTS.md">
...content...
</project_instructions>
</project_context>

<model>
You are powered by the model {name} (id: {id}, provider: {provider}).
</model>

<cwd>
/abs/cwd
</cwd>
```

Details:
- When the model's name equals its id, the model line reads `(provider: X)` instead.
- Backslashes in the cwd are rendered as `/`.
- If none of grep, find or ls is active, the rule `Use bash for file operations like ls, rg, find` is added.
- Rules are de-duplicated and trimmed.

**Context files** (`resource-loader.ts:214-309`):
- Per directory, the first existing file among `AGENTS.override.md`, `AGENTS.md`, `AGENTS.MD`, `CLAUDE.md`, `CLAUDE.MD` is used. A BOM is stripped.
- The global file (`~/.pi/agent/`) comes first, then every ancestor from the filesystem root down to the cwd, de-duplicated by real path.
- `-nc` disables discovery.

**Current date:** not found. This version injects no date.

## 5. CLI surface (`docs/cli.md`, `src/main.ts`, `src/modes/print-mode.ts`)

**Usage:** `pi [options] [--] [@files...] [messages...]`

**Mode selection:**
- `--mode rpc` gives RPC; `--mode json` gives JSON.
- `-p`/`--print`, or stdin or stdout not being a TTY, gives print mode.
- Otherwise the interactive TUI starts.

**Prompt input:**
- Piped stdin is read whole and `.trim()`med.
- `@file` arguments are wrapped as `<file name="ABS">\ncontent\n</file>\n`. Images are attached.
- The first message is built as `[stdin, fileText, messages[0]].join("")`, with no separator.
- The remaining messages are sent as later prompts, one after another.

**Main flags:**
- Model: `--provider`, `--model <pattern[:thinking]>`, `--api-key`, `--thinking off|minimal|low|medium|high|xhigh|max`, `--models`, `--list-models`.
- Sessions: `-c/--continue`, `-r/--resume`, `--session`, `--session-id`, `--fork`, `--session-dir`, `--no-session`, `-n/--name`.
- Tools: `-t/--tools`, `-xt/--exclude-tools`, `-nt/--no-tools`, `-nbt/--no-builtin-tools`.
- Prompt and context: `--system-prompt`, `--append-system-prompt`, `-nc`.
- Other: `--agent-dir`, `--offline`.

**Environment variables:**
- Keys: `ANTHROPIC_API_KEY` (but `ANTHROPIC_OAUTH_TOKEN` wins if both are set; `ANTHROPIC_AUTH_TOKEN` is sent as a Bearer token), `OPENAI_API_KEY`, and one per provider (`packages/ai/src/env-api-keys.ts:85-125`).
- Others: `PI_CODING_AGENT_DIR`, `PI_CODING_AGENT_SESSION_DIR`, `PI_CACHE_RETENTION=long`, `PI_OFFLINE`.
- Pi sets `AI_AGENT=pi` and `PI_CODING_AGENT=true` for child processes.

**Default model** (`model-resolver.ts:540-610`):
1. The first `--models` entry.
2. Otherwise, the saved default from settings, if its provider has credentials.
3. Otherwise, the first credentialed provider in `defaultModelPerProvider` order. Bedrock comes first, then `anthropic: "claude-opus-5-5"`; OpenAI's default is `"gpt-6.2-sol"`.
4. Otherwise, the first available model.

The default thinking level is `"medium"` (`defaults.ts`).

**Print-mode output:** each text block of the last assistant message is written followed by `"\n"`.

**Exit codes:**
- `0`: success.
- `1`: assistant `stopReason` was `error` or `aborted` (the message goes to stderr), or `length` (stderr gets "Response was truncated: the model reached its output token limit."), or an exception or startup failure (no models, extension load failure).
- `143` on SIGTERM, `129` on SIGHUP.
- `pi auth check` exits 0, 1 or 2.

**RPC mode:** JSONL commands on stdin with an optional `id` (`prompt`, `steer`, `follow_up`, `abort`, `get_state`, …, see `docs/rpc-commands.md`). Responses look like `{"id","type":"response","command","success","data"}`. Framing splits on LF only.

## 6. Session persistence

**Location:** `~/.pi/agent/sessions/--<cwd with leading / removed and / \ : replaced by ->--/<ISO-ts with : and . replaced by ->_<sessionId>.jsonl`.
- The session id is a UUIDv7.
- The file is created only when the first user or assistant message arrives (opened with `wx`). After that each entry is appended with `appendFileSync`.

**Format:** version 3 (`CURRENT_SESSION_VERSION`). The first line is the header `{type:"session",version,id,timestamp(ISO),cwd,parentSession?}`. Every other entry has `{type,id(8 hex),parentId|null,timestamp(ISO)}`.

| Entry type | Extra fields |
|---|---|
| `message` | `message: AgentMessage`; roles: system, user, assistant, toolResult, custom, bashExecution |
| `model_change` | `provider`, `modelId` |
| `thinking_level_change` | `thinkingLevel` |
| `compaction` | `summary`, `firstKeptEntryId`, `tokensBefore`, `details?`, `systemMessage?` |
| `branch_summary` | `fromId`, `summary` |
| `custom` | not part of model context |
| `custom_message` | goes into model context |
| `label` | `targetId`, `label` |
| `session_info` | `name?` |
| `usage` | `kind`, `provider`, `model`, `usage` |
| `context_edit` | `targetId`, `replacement` |

Verbatim example from `docs/session-format.md`:
```json
{"type":"session","version":3,"id":"uuid","timestamp":"2024-12-03T14:00:00.000Z","cwd":"/path/to/project"}
{"type":"message","id":"a1b2c3d4","parentId":"prev1234","timestamp":"2024-12-03T14:00:01.000Z","message":{"role":"user","content":"Hello","timestamp":1733234401000}}
{"type":"message","id":"c3d4e5f6","parentId":"b2c3d4e5","timestamp":"2024-12-03T14:00:03.000Z","message":{"role":"toolResult","toolCallId":"call_123","toolName":"bash","content":[{"type":"text","text":"output"}],"isError":false,"timestamp":1733234403000}}
```

**Tree and loading:**
- The active leaf is the last entry in the file. The context is the path walked from the leaf to the root through `parentId`.
- Branching appends a new child of an earlier entry, in the same file.
- Malformed lines are skipped. A file without a valid header is rejected. Migrations v1→v2 (add id and parentId) and v2→v3 (`hookMessage` becomes `custom`) rewrite the whole file.

**Continue:** `-c` takes the `.jsonl` file with the newest mtime in the cwd's session directory.

**Compaction:**
- Defaults: `{enabled:true, reserveTokens:16384, keepRecentTokens:20000}`.
- Triggers when `contextTokens > contextWindow - reserveTokens`, where `contextTokens` is the last assistant usage plus `chars/4` estimates for later messages.
- A cut point is never placed at a tool result.
- The summary is sent to the model as a user message:

> `The conversation history before this point was compacted into the following summary:\n\n<summary>\n…\n</summary>`

- The summarisation prompts are in `core/compaction/compaction.ts:509, 579, 931` and `utils.ts:162`.

## 7. Provider wire format (`packages/ai/src/api/anthropic-messages.ts`, `openai-completions.ts`, `transform-messages.ts`, `simple-options.ts`, `utils/sse.ts`, `utils/streaming-json.ts`, `utils/json-parse.ts`)

Pi calls the official SDKs (`@anthropic-ai/sdk`, `openai`) with `maxRetries: 0`. The SDKs are not in the clone, so the exact URL and default headers below are the SDKs' standard behaviour, which I could not check in this repo. Streaming is always on; there is no non-streaming path.

### Anthropic Messages

**Request:**
- `POST https://api.anthropic.com/v1/messages` (the SDK adds `?beta=true`).
- Headers:
  - `x-api-key`, `anthropic-version: 2023-06-01`, `anthropic-beta` (comma-joined).
  - `anthropic-beta` includes `fine-grained-tool-streaming-2025-05-14` only for models where the `supportsEagerToolInputStreaming` compat flag is off (it defaults to true), and `interleaved-thinking-2025-05-14` when thinking is on.
  - `anthropic-dangerous-direct-browser-access: true`, and a pi `User-Agent`.
  - A key containing `sk-ant-oat` switches to OAuth (Bearer auth plus Claude Code identity). Skip that in a port.
- Body:
  - `model`, `max_tokens`, `stream:true`.
  - `system`: an array of `{type:"text",text,cache_control}`.
  - `messages`.
  - `tools: [{name, description, eager_input_streaming:true, input_schema:{type:"object",properties,required}, cache_control on the last tool only}]`.
  - `thinking: {type:"enabled", budget_tokens, display:"summarized"}`. The level→budget map is `minimal 1024, low 2048, medium 8192, high 16384`, with xhigh and max clamped to high, and `budget ≤ maxTokens-1024`. Adaptive models use `{type:"adaptive"}` plus `output_config.effort`.
  - `temperature` only when thinking is off.

**Message encoding:**
- User messages become a string or blocks: text, or image `{type:"image",source:{type:"base64",media_type,data}}`.
- Assistant blocks:
  - text
  - `{type:"thinking",thinking,signature}`; thinking without a signature is sent as plain text
  - `redacted_thinking`
  - `{type:"tool_use",id,name,input}`
- Consecutive tool results are merged into one user message of `{type:"tool_result",tool_use_id,content,is_error}`. `content` is a `"\n"`-joined string when it is all text, and a block array when it contains images.
- Unpaired surrogates are stripped.

**Caching:** `cache_control:{type:"ephemeral"}`, plus `ttl:"1h"` when `PI_CACHE_RETENTION=long`. It goes on the system blocks, the last tool, and the last block of the last user message.

**Stream events:**
- Pi's own SSE decoder handles LF, CRLF and CR line ends, `:` comments, and joins multi-line `data` with `\n`. Events are selected by the `event:` name.
- `message_start` gives the id and usage.
- `content_block_start` (text, thinking, redacted_thinking, tool_use) emits `*_start`.
- `content_block_delta`: `text_delta`, `thinking_delta`, `input_json_delta` (emitted as `toolcall_delta` with the raw string; a lenient incremental JSON parser fills the partial arguments), and `signature_delta` (no event).
- `content_block_stop` emits `*_end`. For a tool call, the finished arguments come from `parseToolCallArguments`. Invalid JSON, or JSON that is not an object, gives `{arguments:{}, argumentsError: "<msg>\n\nReceived arguments:\n<raw>"}`.
- `message_delta` gives `stop_reason` and usage.
- `ping` is ignored. `event: error` throws.
- Stop-reason mapping:

| Anthropic `stop_reason` | pi `StopReason` |
|---|---|
| `end_turn`, `pause_turn`, `stop_sequence` | `stop` |
| `max_tokens` | `length` |
| `tool_use` | `toolUse` |
| `refusal`, `sensitive` | `error` |

- Usage: `input = input_tokens`, `output = output_tokens`, `cacheRead = cache_read_input_tokens`, `cacheWrite = cache_creation_input_tokens`.

### OpenAI-compatible Chat Completions

The built-in `openai` provider actually uses the Responses API. `openai-completions` serves the other OpenAI-compatible providers and custom base URLs.

**Request:**
- `POST {baseUrl}/chat/completions` with `Authorization: Bearer`.
- Body:
  - `model`, `messages`, `stream:true`, `stream_options:{include_usage:true}`.
  - `max_completion_tokens`, or `max_tokens` per the compat flags.
  - `tools:[{type:"function",function:{name,description,parameters}}]`.
  - `reasoning_effort` when supported.
  - `prompt_cache_key` (the session id) for api.openai.com.

**Message encoding:**
- The system prompt is the first message, with role `developer` for OpenAI reasoning models and `system` otherwise.
- User images are sent as `image_url` data URLs.
- Assistant messages: `content` is a string or `null`, and `tool_calls:[{id,type:"function",function:{name,arguments:JSON.stringify(args)}}]`.
- Tool results are `{role:"tool",tool_call_id,content:<text joined "\n">}`. Empty content becomes `"(no tool output)"`.
- Images from tool results are re-sent in a following user message with `"Attached image(s) from tool result:"`.
- Per-provider quirks live in the `compat` flags (table at `openai-completions.ts:1537-1687`).

**Stream parsing:**
- Only `choices[0].delta` is read. `reasoning_content`, `reasoning` or `reasoning_text` becomes a thinking block. `content` becomes a text block.
- `tool_calls[i]` is matched by `index`, then by `id`. `id` and `name` are filled in as they arrive, and `arguments` are concatenated.
- `finish_reason` mapping:

| `finish_reason` | pi `StopReason` |
|---|---|
| `stop`, `end` | `stop` |
| `length` | `length` |
| `tool_calls` | `toolUse` |
| `content_filter` and any other value | `error` |

- A stream that ends with no `finish_reason` is an error by default.
- Usage: `input = prompt_tokens - cached_tokens`, `cacheRead = prompt_tokens_details.cached_tokens`, `output = completion_tokens`.
- Your port must treat `data: [DONE]` as the end of the stream; the SDK handles it in pi.

**Provider-level retries** (`utils/provider-retry.ts`): 0 by default. When enabled, they cover 408, 409, 429 and ≥500, honour `retry-after`, and never retry once streaming has started.

## 8. JSON / RPC output (`docs/json.md`, `src/modes/json-event.ts`)

JSON mode writes one JSON object per line, terminated by LF. The first record is the session header:
```
{"type":"session","version":3,"id":…,"timestamp":…,"cwd":…}
```

Then come events:
- `agent_start`
- `turn_start`
- `message_start {message}`
- `message_update {usage, assistantMessageEvent}`. This is delta-only: `partial` is removed, and `toolcall_start` gains `id` and `toolName`.
- `message_end {message}`
- `tool_execution_start {toolCallId, toolName, args}`
- `tool_execution_update {toolCallId, toolName, args, partialResult}`
- `tool_execution_end {toolCallId, toolName, result, isError, durationMs?}`
- `turn_end {message, toolResults}`
- `agent_end {messages, willRetry}`
- `agent_settled {aborted}`
- Session-level: `queue_update {steering, followUp}`, `compaction_start {reason}`, `compaction_end {reason, result?, aborted, willRetry, errorMessage?}`, `auto_retry_start {attempt, maxAttempts, delayMs, errorMessage}`, `auto_retry_end {success, attempt, finalError?}`, `thinking_level_changed`, `session_info_changed`, `entry_appended`.

`assistantMessageEvent.type` is one of: `text_start`, `text_delta`, `text_end` (`content`), `thinking_*`, `toolcall_start`, `toolcall_delta`, `toolcall_end` (`toolCall`), `done`, `error`.

Message shapes are in `docs/message-types.md`:
- Assistant: `{role:"assistant",content,api,provider,model,usage,stopReason,errorMessage?,timestamp}`.
- `usage`: `{input,output,cacheRead,cacheWrite,totalTokens,cost:{input,output,cacheRead,cacheWrite,total}}`.

## 9. Reusable tests and fixtures

There are no recorded SSE streams and no payload goldens; the provider tests mock the SDKs. The tests use vitest against TypeScript APIs, but their inputs and expected strings carry over directly.

**Most reusable:**
- `packages/coding-agent/test/tools.test.ts` (~141 cases): read, write, edit, bash and truncation. It covers the exact notices, the edit error texts, fuzzy matching, CRLF and BOM, the bash exit-code text, the 137/143 signal codes, and tail truncation.
- `packages/ai/test/sse.test.ts`, `json-parse.test.ts` (argumentsError texts), `streaming-json.test.ts` (partial-JSON vectors), and `packages/ai/test/data/json-test-suite.json` (the JSONTestSuite data).
- `packages/agent/test/agent-loop.test.ts` (~39 cases, mock stream function): ordering, parallel and sequential execution, steering, abort, the length stop, `terminate`.
- `packages/coding-agent/test/session-manager/{migration,file-operations,tree-traversal,build-context}.test.ts`.
- `packages/coding-agent/test/compaction.test.ts`.
- Fixtures: `packages/coding-agent/test/fixtures/{large-session,before-compaction}.jsonl`. Both are real sessions in the old v1 format, so they suit migration tests.
- `packages/coding-agent/test/args.test.ts` (90 flag-parsing cases).
- `packages/ai/test/anthropic-sse-parsing.test.ts`: inline SSE event sequences.
- `packages/coding-agent/test/print-mode.test.ts`: exit-code behaviour.
- `packages/ai/src/providers/faux.ts`: a scriptable fake provider to imitate.

## 10. Recommended minimum viable subset

**Stage 1 — core library: JSON, UTF-8, truncation.**
- Must match exactly: `truncateHead` and `truncateTail`, the 2000-line and 50KB constants, `formatSize`, and line counting.
- Test against the JSON test-suite blob and `sse.test.ts`.

**Stage 2 — tools (read, write, edit, bash) runnable without a model.**
- Must match exactly:
  - every notice and error string
  - read's offset/limit semantics, including the `split("\n")` line count
  - edit's LF normalisation, BOM and CRLF preservation, exact-then-fuzzy matching, uniqueness, overlap and all-or-nothing rules
  - bash's merged output, status-text format, exit-code reporting and timeout text
- Can simplify:
  - image reads: return a "not supported" note or the raw base64 without resizing
  - Unicode path spellings and `file://` handling
  - edit's diff and patch `details`
  - bash's streaming updates (write the temp file only once the output is truncated)
- Port `tools.test.ts` cases as table tests.

**Stage 3 — one provider (Anthropic Messages over SSE) plus the agent loop, in print mode.**
- Must match exactly:
  - the system prompt text and section order
  - the tool definitions and descriptions
  - the `tool_result` merge
  - the stop-reason mapping
  - loop semantics: tool errors become `isError` results, the length stop fails every call, an error or abort stops the loop, results stay in issue order
  - print-mode stdout and the exit codes
- Can simplify:
  - run tools sequentially (the transcript is identical either way)
  - no steering or follow-up queues
  - no thinking, or a fixed budget
  - one `cache_control` on the system prompt and the last user block
  - no OAuth, no message threads, no betas except `interleaved-thinking`
  - you need your own TLS (or a localhost TLS-terminating proxy)

**Stage 4 — JSONL sessions.**
- Must match exactly:
  - the v3 header and entry shapes
  - 8-hex `id` and `parentId`
  - ISO entry timestamps and epoch-millisecond message timestamps
  - the directory naming
  - deferred file creation
  - leaf = last entry
  - `-c` picks the newest mtime
  - dropping error/aborted assistant messages and adding synthetic `"No result provided"` tool results on replay
- Can simplify: skip v1/v2 migration, branching UI, labels, custom entries, and `usage` / `context_edit` entries.

**Stage 5 — `--mode json`, then OpenAI-compatible chat completions.**
- JSON events must match: names, order, the delta-only `message_update`, and `agent_settled`.
- For OpenAI, the `role:"tool"` encoding, the tool-call delta accumulation and the `[DONE]` handling must match. The compat flags can be reduced to the `max_tokens` field choice and the system/developer role.

**Stage 6 — the larger pieces.**
- Auto-retry with backoff: 3 tries, 2 s base, matched against the retryable-error patterns.
- Compaction: reserve 16384, keep 20000, plus the summary prompts.
- Steering and follow-up queues, parallel tool execution, and grep/find/ls.
- Leave out: RPC, the TUI, extensions, skills, MCP and codemode.
