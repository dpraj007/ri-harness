# Ri build plan

Ri is a rewrite of the [Pi](https://pi.dev) coding-agent harness in
[Rattle](https://github.com/anthropics/rattle). This file is the working plan: each stage has a goal,
what gets built, and the check that has to pass before the stage counts as done.

Status values: `todo`, `in progress`, `done`, `blocked`.

## Constraints that shape the plan

These come from reading both code bases. Details and citations are in `docs/research/`.

| Fact | Consequence |
|---|---|
| Rattle has no released compiler binary. Bootstrapping takes 4–6 hours on 12 x86-64 cores with 32 GB. | The compiler is bootstrapped in GitHub Actions, in resumable segments, and published as a toolchain bundle. |
| Rattle targets x86-64 Linux only. The development machine is Windows on ARM64. | Shipped binaries are built and benchmarked on x86-64 CI runners. Local work uses ordinary `cargo`. |
| Rattle has a Rust dialect (`.rs` files) that needs no handwritten proofs. | Ri is written in the subset of Rust that both `rustc` and Rattle accept, so every change is tested with `cargo test` first. |
| Rattle's standard library has files, stdio, args, env, time and TCP, but no process spawning, TLS, HTTP or JSON. | JSON, SSE and HTTP/1.1 are written from scratch. Child processes go through libc FFI. HTTPS goes through a `curl` child process. |
| Code that calls C is outside what Rattle verifies. | All foreign calls live in one crate (`ri_os`). The pure-logic crates stay free of them so they can later be built with proofs on. |
| Pi's default tool set is `read`, `bash`, `edit`, `write`; it has no turn limit and no permission system. | The minimal Ri matches that exactly: same tool names, schemas, descriptions and result strings. |

## Milestone A: a minimal Ri that runs end to end

### Stage 0 — repository and plan · `done`

- **Build:** public repository, licence, this plan, the two research reports.
- **Check:** the repository is public and contains `PLAN.md`, `README.md`, `LICENSE`, `NOTICE` and `docs/research/`.

### Stage 1 — Rattle toolchain · `in progress`

- **Build:** a workflow that bootstraps the Rattle compiler at a pinned commit across chained jobs,
  checkpointing between them; a toolchain bundle (compiler plus standard-library interfaces) published as a
  release of this repository; a hello-world program compiled from that bundle.
- **Check:**
  1. Bootstrap stages 4 and 5 are byte-identical (Rattle's own reproducibility check).
  2. A CI job that starts from the published bundle compiles `hello` and its output is exactly `hello`.
  3. The bundle's SHA-256 is recorded in the release notes.

### Stage 2 — pure-logic crates · `in progress` (waiting on the Rattle toolchain)

- **Build:** four crates with no OS access and no foreign code:
  `ri_json` (value, strict parser, serialiser matching `JSON.stringify`),
  `ri_text` (head and tail truncation with Pi's limits of 2000 lines and 50 KB, size formatting, the
  text of the `read` and `bash` results),
  `ri_edit` (the edit tool's matching and replacement algorithm),
  `ri_wire` (SSE decoder, HTTP/1.1 response and chunked-body parsing, URLs).
- **Check:**
  1. ✅ `cargo test` passes for each crate (228 checks across the four).
  2. ✅ The JSONTestSuite accept and reject cases pass.
  3. ✅ Truncation and edit cases taken from Pi's tests produce the same output.
  4. ⏳ The same checks, compiled by Rattle into `ri_selftest` in CI, pass one per process.

### Stage 3 — operating-system crate and tools · `in progress` (waiting on the Rattle toolchain)

- **Build:** `ri_os`, the only crate with `unsafe` code: child processes through libc
  (`posix_spawnp`, `poll`, `waitpid`), with merged output, timeouts and process-group kill. On top of
  it, `ri_tools`: the four tools `read`, `write`, `edit` and `bash`, with Pi's schemas, descriptions,
  notices and error strings.
- **Check:**
  1. ✅ `ri_os` checks pass on Linux for both aarch64 and x86-64.
  2. ✅ Tool checks ported from Pi's `tools.test.ts` pass under `cargo test` on Linux, and all 30 tool
     calls in the Pi recordings replay with identical results.
  3. ⏳ The same checks pass in the Rattle-built binary in CI.
  4. ✅ `ri --tool <name> '<json>'` runs one tool without a model and prints its result.

### Stage 4 — provider, agent loop and print mode · `in progress` (waiting on the Rattle toolchain)

- **Build:** `ri_agent` (Anthropic Messages request builder and stream parser, tool-argument
  validation, the agent loop with Pi's retry policy, Pi's system prompt, print-mode output and exit
  codes), `ri_cli` (arguments, context files, an HTTP/1.1 client over TCP, a `curl` child for HTTPS)
  and the `ri` binary.
- **Check:**
  1. ✅ Against the scripted fake model server, nine scenarios pass: plain answer, one tool call,
     several tool calls in one turn, an edit flow, tool errors, output-limit stop, provider error,
     in-stream error and a 20-turn tool loop.
  2. ✅ Differential check: for every scenario, the requests `ri` sends, its stdout, stderr, exit code
     and the files it leaves are identical to the recording of the real Pi 1.10.0, apart from the
     documented system-prompt differences. CI runs this on every push (`tests/faux/run-ri-all.sh`).
  3. ⏳ The same comparison passes with the Rattle-built binary.
  4. ⏳ If an API key is available, one live run edits a file in a scratch directory.

Milestone A is reached when stage 4's checks pass with the Rattle-built binary.

## Milestone B: benchmark against Pi

### Stage 5 — benchmark · `in progress` (waiting on the Rattle toolchain)

- **Build:** a benchmark workflow on an x86-64 runner (`bench/`, `.github/workflows/bench.yml`). Both
  harnesses talk to the same fake model server, so the numbers measure the harness and not the model.
- **Measures:** start-up time, wall time for a one-request answer, a one-tool run and a 20-turn tool
  loop, peak memory, CPU time and install size. The `rustc` build of Ri is one column; the Rattle
  build will be another.
- **Check:**
  1. ✅ Both harnesses finish every workload with the same number of requests and pass the same
     validation, before and after timing.
  2. ✅ Each number comes from 30 runs and is reported with its spread.
  3. ✅ One workflow dispatch regenerates the report and the raw data.
  4. ✅ Reference build measured twice (`bench/results/`): the ratios agree between runs.
  5. ⏳ The Rattle-built binary is measured as well.

## Later stages

| Stage | Build | Check |
|---|---|---|
| 6 | JSONL sessions in Pi's version-3 format, `--continue` | Ri reads a session written by Pi and Pi reads one written by Ri |
| 7 | `--mode json` event stream | Event names and order match Pi's for the stage 4 scenarios |
| 8 | OpenAI-compatible chat completions | Stage 4 scenarios pass against a fake chat-completions server |
| 9 | Retry with backoff, compaction | Fake server returns 529 then succeeds; a long session compacts and continues |
| 10 | The pure-logic crates built with proofs on | Rattle proves them memory-safe with no handwritten proofs |

## Working rules

- Every stage lands with its tests. A stage is not marked done until its checks pass in CI.
- Tool strings that the model sees are copied from Pi and covered by tests, so drift is caught.
- Benchmark numbers are published with the commands that produced them.
