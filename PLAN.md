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
| Code that calls C is outside what Rattle verifies. | The pure-logic crate is kept free of FFI so it can later be built with proofs on. |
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

### Stage 2 — core library (`ri-core`) · `todo`

- **Build:** JSON value, parser and serialiser; UTF-8-safe head and tail truncation with Pi's limits
  (2000 lines, 50 KB) and size formatting; SSE decoder; line utilities. No OS access.
- **Check:**
  1. `cargo test -p ri-core` passes.
  2. The JSONTestSuite accept and reject cases pass.
  3. Truncation cases taken from Pi's tests produce the same output.
  4. The same test binary, compiled by Rattle in CI, passes.

### Stage 3 — tools · `todo`

- **Build:** `read`, `write`, `edit` and `bash`, with Pi's schemas, descriptions, notices and error strings.
  `bash` runs `/bin/bash -c` in its own process group with merged output, optional timeout and tail
  truncation.
- **Check:**
  1. Table tests ported from Pi's `tools.test.ts` pass under `cargo test` in a Linux container.
  2. The same tests pass in the Rattle-built binary in CI.
  3. `ri --tool <name> '<json>'` runs one tool without a model and prints its result.

### Stage 4 — provider, agent loop and print mode · `todo`

- **Build:** HTTP/1.1 client over TCP with streaming; `curl` child for HTTPS; Anthropic Messages request
  builder and stream parser; the agent loop; Pi's system prompt; argument parsing; print-mode output and
  exit codes.
- **Check:**
  1. Against a scripted fake model server, five scenarios pass: plain answer, one tool call, several
     tool calls in one turn, output-limit stop, and provider error. For each, the requests Ri sends,
     its stdout and its exit code match the recorded expectation.
  2. Differential check: Pi runs the same scenarios against the same server, and the message and tool
     content of the requests is equivalent.
  3. If an API key is available, one live run edits a file in a scratch directory.

Milestone A is reached when stage 4's checks pass with the Rattle-built binary.

## Milestone B: benchmark against Pi

### Stage 5 — benchmark · `todo`

- **Build:** a benchmark workflow on an x86-64 runner. Both harnesses talk to the same fake model server,
  so the numbers measure the harness and not the model.
- **Measures:** start-up time, time to first request, wall time for a one-turn answer, wall time for a
  20-turn tool loop, peak memory, and install size. A `rustc` build of Ri is included as a third column.
- **Check:**
  1. Both harnesses finish every scenario with the same number of requests and equivalent tool
     transcripts.
  2. Each number comes from at least 20 runs and is reported with its spread.
  3. One workflow dispatch regenerates the table and the raw data in `bench/results/`.

## Later stages

| Stage | Build | Check |
|---|---|---|
| 6 | JSONL sessions in Pi's version-3 format, `--continue` | Ri reads a session written by Pi and Pi reads one written by Ri |
| 7 | `--mode json` event stream | Event names and order match Pi's for the stage 4 scenarios |
| 8 | OpenAI-compatible chat completions | Stage 4 scenarios pass against a fake chat-completions server |
| 9 | Retry with backoff, compaction | Fake server returns 529 then succeeds; a long session compacts and continues |
| 10 | `ri-core` built with proofs on | Rattle proves the crate memory-safe with no handwritten proofs |

## Working rules

- Every stage lands with its tests. A stage is not marked done until its checks pass in CI.
- Tool strings that the model sees are copied from Pi and covered by tests, so drift is caught.
- Benchmark numbers are published with the commands that produced them.
