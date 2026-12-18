# Harness overhead: Pi versus Ri

Run on 2026-12-18T20:36:05Z, commit `65837a05b242`, AMD EPYC 7763 64-Core Processor (x86_64, 4 cores). Harnesses: pi, ri-rustc. Wall clock: 30 timed runs per harness and workload in 5 rounds of 6 (plus 2 warm-up runs per round), harness order shuffled every round (seed 809670843). Memory and CPU: 10 GNU time runs per harness and workload, interleaved.

## How to read this

- This measures the **harness**, not a model. Every harness talks to the same scripted fake
  Anthropic server (`tests/faux/server.py --repeat`) with no artificial delay, so a run's time is
  the harness's own start-up, request building, response parsing, tool execution and output.
- The fake server's own response time is inside every number, equally for each harness. It is a
  single-threaded Python process on the same machine, so it also competes for CPU.
- `one-tool` and `loop-20` run real tools: their times include running bash and doing small file
  reads and writes, exactly as the agent loop would.
- Ratios divide each Ri build by Pi; below 1 means Ri needed less time, memory or space.
- Numbers are only comparable with numbers from the same machine and the same run. Very short
  times (`startup` for Ri) are near the resolution of process timing and more sensitive to noise.
- Every run was validated: see "Validity checks". A harness that did less work would have been
  rejected instead of looking fast.

## Workloads

| Workload | What it does |
|---|---|
| startup | `--version`: process start-up only, no server |
| plain-answer | 1 request, one text reply |
| one-tool | 2 requests, one bash tool call |
| loop-20 | 21 requests, 20 tool calls (bash, read, write, edit) |

## Wall-clock time (hyperfine, mean ± sd)

Mean of all timed runs, from process start to exit. The ratio columns divide the mean (or median) by Pi's: below 1 means faster than Pi. When the two ratios disagree, the times are not normally distributed (for example a few slow runs): look at the spread before quoting either.

| Workload | pi | ri-rustc | ri-rustc / pi (mean) | ri-rustc / pi (median) |
|---|---|---|---|---|
| startup | 238 ms ± 2.84 ms | 1.62 ms ± 0.04 ms | 0.0068 | 0.00675 |
| plain-answer | 348 ms ± 3.54 ms | 2.64 ms ± 0.46 ms | 0.00759 | 0.00678 |
| one-tool | 439 ms ± 8.47 ms | 5.40 ms ± 0.11 ms | 0.0123 | 0.0123 |
| loop-20 | 534 ms ± 5.38 ms | 37.3 ms ± 1.31 ms | 0.0698 | 0.0697 |

Spread:

| Workload | pi | ri-rustc |
|---|---|---|
| startup | sd 2.84 ms (1.2%), median 238 ms, 233 ms to 244 ms | sd 0.04 ms (2.7%), median 1.61 ms, 1.57 ms to 1.75 ms |
| plain-answer | sd 3.54 ms (1.0%), median 348 ms, 342 ms to 358 ms | sd 0.46 ms (17.3%), median 2.36 ms, 2.29 ms to 3.67 ms |
| one-tool | sd 8.47 ms (1.9%), median 438 ms, 427 ms to 470 ms | sd 0.11 ms (2.1%), median 5.37 ms, 5.31 ms to 5.89 ms |
| loop-20 | sd 5.38 ms (1.0%), median 534 ms, 523 ms to 546 ms | sd 1.31 ms (3.5%), median 37.2 ms, 34.8 ms to 41.0 ms |

## Peak resident memory (GNU time, median of 10)

Maximum resident set size of the largest process in the run (the harness itself; tool subprocesses are much smaller).

| Workload | pi | ri-rustc | ri-rustc / pi |
|---|---|---|---|
| startup | 97.2 MiB | 2.4 MiB | 0.0252 |
| plain-answer | 109.6 MiB | 2.5 MiB | 0.0228 |
| one-tool | 125.1 MiB | 3.5 MiB | 0.0276 |
| loop-20 | 127.6 MiB | 3.5 MiB | 0.0277 |

Spread:

| Workload | pi | ri-rustc |
|---|---|---|
| startup | 95.2 MiB to 98.0 MiB (mean 96.9 MiB) | 2.3 MiB to 2.5 MiB (mean 2.4 MiB) |
| plain-answer | 109.0 MiB to 110.2 MiB (mean 109.6 MiB) | 2.4 MiB to 2.6 MiB (mean 2.5 MiB) |
| one-tool | 123.4 MiB to 125.6 MiB (mean 124.9 MiB) | 3.4 MiB to 3.6 MiB (mean 3.5 MiB) |
| loop-20 | 126.0 MiB to 128.7 MiB (mean 127.5 MiB) | 3.5 MiB to 3.6 MiB (mean 3.5 MiB) |

## CPU time, user + system (GNU time, median of 10)

Includes the CPU time of tool subprocesses (bash and what it runs). GNU time reports in steps of 10 ms, so small values are coarse; the next table has finer resolution.

| Workload | pi | ri-rustc | ri-rustc / pi |
|---|---|---|---|
| startup | 275 ms | < 10 ms | n/a |
| plain-answer | 410 ms | < 10 ms | n/a |
| one-tool | 500 ms | < 10 ms | n/a |
| loop-20 | 745 ms | 10.0 ms | 0.0134 |

Spread:

| Workload | pi | ri-rustc |
|---|---|---|
| startup | 270 ms to 290 ms (mean 276 ms) | < 10 ms to < 10 ms (mean < 10 ms) |
| plain-answer | 390 ms to 420 ms (mean 407 ms) | < 10 ms to < 10 ms (mean < 10 ms) |
| one-tool | 490 ms to 540 ms (mean 505 ms) | < 10 ms to < 10 ms (mean < 10 ms) |
| loop-20 | 730 ms to 750 ms (mean 743 ms) | 10.0 ms to 10.0 ms (mean 10.0 ms) |

## CPU time, user + system (hyperfine, mean)

From the same timed runs as the wall-clock table, at microsecond resolution.

| Workload | pi | ri-rustc | ri-rustc / pi |
|---|---|---|---|
| startup | 290 ms | 1.42 ms | 0.00488 |
| plain-answer | 418 ms | 1.81 ms | 0.00434 |
| one-tool | 513 ms | 3.24 ms | 0.00632 |
| loop-20 | 746 ms | 21.4 ms | 0.0286 |

Spread:

| Workload | pi | ri-rustc |
|---|---|---|
| startup | 281 ms to 302 ms (mean 290 ms) | 1.38 ms to 1.54 ms (mean 1.42 ms) |
| plain-answer | 408 ms to 430 ms (mean 418 ms) | 1.65 ms to 2.30 ms (mean 1.81 ms) |
| one-tool | 498 ms to 537 ms (mean 513 ms) | 3.13 ms to 3.49 ms (mean 3.24 ms) |
| loop-20 | 728 ms to 761 ms (mean 746 ms) | 21.0 ms to 22.6 ms (mean 21.4 ms) |

## Install footprint

Apparent size (the sum of file lengths). Shared system libraries such as libc are not counted for either harness.

| Harness | What is counted | Parts | Total | ratio to pi |
|---|---|---|---|---|
| pi | `@earendil-works/pi-coding-agent@1.10.0` (16264 files, with its dependencies) + the `node` binary | 118.8 MiB + 119.1 MiB | 237.9 MiB |  |
| ri-rustc | the `ri` binary | 1.0 MiB | 1.0 MiB | 0.00409 |

## Validity checks

Before timing, one run of each harness on each workload was checked with `tests/faux/check.py` (request count, exact stdout, exit code, files left behind). `startup` only needs exit code 0 and a version on stdout.

| Workload | Harness | Result | Exit code |
|---|---|---|---|
| startup | pi | pass | 0 |
| startup | ri-rustc | pass | 0 |
| plain-answer | pi | pass | 0 |
| plain-answer | ri-rustc | pass | 0 |
| one-tool | pi | pass | 0 |
| one-tool | ri-rustc | pass | 0 |
| loop-20 | pi | pass | 0 |
| loop-20 | ri-rustc | pass | 0 |

After timing, the requests the faux server answered were compared with runs × the scenario's request count. Every run also had to exit 0.

| Workload | Harness | Phase | Runs (incl. warm-up) | Requests expected | Requests served | Exhausted | Result |
|---|---|---|---|---|---|---|---|
| plain-answer | pi | hyperfine | 40 | 40 | 40 | 0 | pass |
| plain-answer | ri-rustc | hyperfine | 40 | 40 | 40 | 0 | pass |
| plain-answer | pi | time | 10 | 10 | 10 | 0 | pass |
| plain-answer | ri-rustc | time | 10 | 10 | 10 | 0 | pass |
| one-tool | pi | hyperfine | 40 | 80 | 80 | 0 | pass |
| one-tool | ri-rustc | hyperfine | 40 | 80 | 80 | 0 | pass |
| one-tool | pi | time | 10 | 20 | 20 | 0 | pass |
| one-tool | ri-rustc | time | 10 | 20 | 20 | 0 | pass |
| loop-20 | pi | hyperfine | 40 | 840 | 840 | 0 | pass |
| loop-20 | ri-rustc | hyperfine | 40 | 840 | 840 | 0 | pass |
| loop-20 | pi | time | 10 | 210 | 210 | 0 | pass |
| loop-20 | ri-rustc | time | 10 | 210 | 210 | 0 | pass |

## Environment

| Item | Value |
|---|---|
| date_utc | 2026-12-18T20:36:05Z |
| cpu_model | AMD EPYC 7763 64-Core Processor |
| cpu_cores | 4 |
| cpu_cores_usable | 4 |
| cpu_governor |  |
| memory_gib | 15.6 |
| kernel | 7.0.0-1020-azure |
| os | Ubuntu 24.04.5 LTS |
| architecture | x86_64 |
| container | False |
| ci | github-actions |
| load_average_at_start | 1.47, 0.47, 0.17 |
| hyperfine_version | 2.0.0 |
| gnu_time_version | time (GNU Time) UNKNOWN |
| python_version | 3.12.3 |
| node_version | v22.23.5 |
| pi_version | 1.10.0 |
| ri_version | ri-rustc: 0.0.1 |
| rustc_version | rustc 1.93.1 (01f6ddf75 2026-02-11) |
| git | commit: 65837a05b242522b4d07c9a41bf46ac33ff30279, dirty: False |
| harness_binaries | pi: pi, ri-rustc: ri |
