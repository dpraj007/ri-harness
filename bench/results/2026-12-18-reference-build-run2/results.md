# Harness overhead: Pi versus Ri

Run on 2026-12-18T20:38:51Z, commit `65837a05b242`, AMD EPYC 9V74 80-Core Processor (x86_64, 4 cores). Harnesses: pi, ri-rustc. Wall clock: 30 timed runs per harness and workload in 5 rounds of 6 (plus 2 warm-up runs per round), harness order shuffled every round (seed 789130288). Memory and CPU: 10 GNU time runs per harness and workload, interleaved.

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
| startup | 189 ms ± 2.03 ms | 1.40 ms ± 0.03 ms | 0.0074 | 0.00738 |
| plain-answer | 276 ms ± 5.43 ms | 2.35 ms ± 0.44 ms | 0.00853 | 0.00782 |
| one-tool | 353 ms ± 7.13 ms | 4.78 ms ± 0.27 ms | 0.0135 | 0.0135 |
| loop-20 | 490 ms ± 22.5 ms | 32.6 ms ± 1.01 ms | 0.0665 | 0.0655 |

Spread:

| Workload | pi | ri-rustc |
|---|---|---|
| startup | sd 2.03 ms (1.1%), median 189 ms, 185 ms to 194 ms | sd 0.03 ms (2.3%), median 1.40 ms, 1.35 ms to 1.48 ms |
| plain-answer | sd 5.43 ms (2.0%), median 274 ms, 267 ms to 294 ms | sd 0.44 ms (18.8%), median 2.14 ms, 1.95 ms to 3.83 ms |
| one-tool | sd 7.13 ms (2.0%), median 353 ms, 337 ms to 369 ms | sd 0.27 ms (5.7%), median 4.78 ms, 3.94 ms to 5.15 ms |
| loop-20 | sd 22.5 ms (4.6%), median 493 ms, 438 ms to 524 ms | sd 1.01 ms (3.1%), median 32.3 ms, 31.0 ms to 34.8 ms |

## Peak resident memory (GNU time, median of 10)

Maximum resident set size of the largest process in the run (the harness itself; tool subprocesses are much smaller).

| Workload | pi | ri-rustc | ri-rustc / pi |
|---|---|---|---|
| startup | 100.5 MiB | 2.6 MiB | 0.0256 |
| plain-answer | 111.6 MiB | 2.6 MiB | 0.0237 |
| one-tool | 127.1 MiB | 3.6 MiB | 0.0287 |
| loop-20 | 129.6 MiB | 3.6 MiB | 0.0281 |

Spread:

| Workload | pi | ri-rustc |
|---|---|---|
| startup | 100.1 MiB to 100.9 MiB (mean 100.5 MiB) | 2.5 MiB to 2.6 MiB (mean 2.6 MiB) |
| plain-answer | 111.3 MiB to 112.5 MiB (mean 111.8 MiB) | 2.6 MiB to 2.7 MiB (mean 2.6 MiB) |
| one-tool | 126.3 MiB to 127.9 MiB (mean 127.2 MiB) | 3.6 MiB to 3.7 MiB (mean 3.6 MiB) |
| loop-20 | 128.7 MiB to 130.3 MiB (mean 129.5 MiB) | 3.6 MiB to 3.7 MiB (mean 3.6 MiB) |

## CPU time, user + system (GNU time, median of 10)

Includes the CPU time of tool subprocesses (bash and what it runs). GNU time reports in steps of 10 ms, so small values are coarse; the next table has finer resolution.

| Workload | pi | ri-rustc | ri-rustc / pi |
|---|---|---|---|
| startup | 230 ms | < 10 ms | n/a |
| plain-answer | 330 ms | < 10 ms | n/a |
| one-tool | 400 ms | < 10 ms | n/a |
| loop-20 | 710 ms | 10.0 ms | 0.0141 |

Spread:

| Workload | pi | ri-rustc |
|---|---|---|
| startup | 220 ms to 230 ms (mean 226 ms) | < 10 ms to < 10 ms (mean < 10 ms) |
| plain-answer | 310 ms to 330 ms (mean 326 ms) | < 10 ms to < 10 ms (mean < 10 ms) |
| one-tool | 400 ms to 420 ms (mean 403 ms) | < 10 ms to < 10 ms (mean < 10 ms) |
| loop-20 | 620 ms to 740 ms (mean 693 ms) | 10.0 ms to 10.0 ms (mean 10.0 ms) |

## CPU time, user + system (hyperfine, mean)

From the same timed runs as the wall-clock table, at microsecond resolution.

| Workload | pi | ri-rustc | ri-rustc / pi |
|---|---|---|---|
| startup | 232 ms | 1.22 ms | 0.00526 |
| plain-answer | 334 ms | 1.64 ms | 0.0049 |
| one-tool | 414 ms | 2.88 ms | 0.00695 |
| loop-20 | 701 ms | 19.1 ms | 0.0272 |

Spread:

| Workload | pi | ri-rustc |
|---|---|---|
| startup | 224 ms to 238 ms (mean 232 ms) | 1.19 ms to 1.30 ms (mean 1.22 ms) |
| plain-answer | 322 ms to 360 ms (mean 334 ms) | 1.43 ms to 2.16 ms (mean 1.64 ms) |
| one-tool | 393 ms to 429 ms (mean 414 ms) | 2.73 ms to 3.06 ms (mean 2.88 ms) |
| loop-20 | 616 ms to 774 ms (mean 701 ms) | 18.4 ms to 20.1 ms (mean 19.1 ms) |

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
| date_utc | 2026-12-18T20:38:51Z |
| cpu_model | AMD EPYC 9V74 80-Core Processor |
| cpu_cores | 4 |
| cpu_cores_usable | 4 |
| cpu_governor |  |
| memory_gib | 15.6 |
| kernel | 7.0.0-1020-azure |
| os | Ubuntu 24.04.5 LTS |
| architecture | x86_64 |
| container | False |
| ci | github-actions |
| load_average_at_start | 1.0, 0.26, 0.09 |
| hyperfine_version | 2.0.0 |
| gnu_time_version | time (GNU Time) UNKNOWN |
| python_version | 3.12.3 |
| node_version | v22.23.5 |
| pi_version | 1.10.0 |
| ri_version | ri-rustc: 0.0.1 |
| rustc_version | rustc 1.93.1 (01f6ddf75 2026-02-11) |
| git | commit: 65837a05b242522b4d07c9a41bf46ac33ff30279, dirty: False |
| harness_binaries | pi: pi, ri-rustc: ri |
