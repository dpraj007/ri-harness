> **Sample only, not a benchmark result.** This report was produced by `bench/docker.sh` with
> `BENCH_RUNS=10` in a development container on an Arm64 laptop (Docker Desktop), to show what
> `results.md` looks like. Do not quote or compare these numbers. Official numbers come from the
> `bench` workflow on x86-64; see `bench/README.md`.

# Harness overhead: Pi versus Ri

Run on 2026-12-18T20:29:16Z, commit `a7187c74e42f` (with local changes), Qualcomm (model 1) (aarch64, 12 cores). Harnesses: pi, ri-rustc. Wall clock: 10 timed runs per harness and workload in 5 rounds of 2 (plus 2 warm-up runs per round), harness order shuffled every round (seed 970596077). Memory and CPU: 10 GNU time runs per harness and workload, interleaved.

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
| startup | 141 ms ± 5.22 ms | 0.95 ms ± 0.14 ms | 0.00673 | 0.00656 |
| plain-answer | 249 ms ± 3.04 ms | 1.86 ms ± 0.15 ms | 0.00749 | 0.00755 |
| one-tool | 260 ms ± 5.71 ms | 8.74 ms ± 16.0 ms | 0.0336 | 0.0141 |
| loop-20 | 321 ms ± 3.09 ms | 289 ms ± 15.3 ms | 0.899 | 0.888 |

Spread:

| Workload | pi | ri-rustc |
|---|---|---|
| startup | sd 5.22 ms (3.7%), median 140 ms, 136 ms to 151 ms | sd 0.14 ms (14.9%), median 0.92 ms, 0.82 ms to 1.31 ms |
| plain-answer | sd 3.04 ms (1.2%), median 250 ms, 243 ms to 252 ms | sd 0.15 ms (7.9%), median 1.89 ms, 1.67 ms to 2.12 ms |
| one-tool | sd 5.71 ms (2.2%), median 259 ms, 254 ms to 270 ms | sd 16.0 ms (182.9%), median 3.67 ms, 3.42 ms to 54.2 ms |
| loop-20 | sd 3.09 ms (1.0%), median 321 ms, 317 ms to 327 ms | sd 15.3 ms (5.3%), median 285 ms, 282 ms to 332 ms |

## Peak resident memory (GNU time, median of 10)

Maximum resident set size of the largest process in the run (the harness itself; tool subprocesses are much smaller).

| Workload | pi | ri-rustc | ri-rustc / pi |
|---|---|---|---|
| startup | 97.1 MiB | 2.0 MiB | 0.0208 |
| plain-answer | 128.3 MiB | 2.0 MiB | 0.0158 |
| one-tool | 128.6 MiB | 2.9 MiB | 0.0227 |
| loop-20 | 132.2 MiB | 2.9 MiB | 0.022 |

Spread:

| Workload | pi | ri-rustc |
|---|---|---|
| startup | 95.9 MiB to 97.7 MiB (mean 96.9 MiB) | 2.0 MiB to 2.0 MiB (mean 2.0 MiB) |
| plain-answer | 127.3 MiB to 128.5 MiB (mean 128.1 MiB) | 2.0 MiB to 2.0 MiB (mean 2.0 MiB) |
| one-tool | 128.1 MiB to 129.4 MiB (mean 128.6 MiB) | 2.9 MiB to 2.9 MiB (mean 2.9 MiB) |
| loop-20 | 131.4 MiB to 132.8 MiB (mean 132.2 MiB) | 2.9 MiB to 2.9 MiB (mean 2.9 MiB) |

## CPU time, user + system (GNU time, median of 10)

Includes the CPU time of tool subprocesses (bash and what it runs). GNU time reports in steps of 10 ms, so small values are coarse; the next table has finer resolution.

| Workload | pi | ri-rustc | ri-rustc / pi |
|---|---|---|---|
| startup | 160 ms | < 10 ms | n/a |
| plain-answer | 290 ms | < 10 ms | n/a |
| one-tool | 305 ms | < 10 ms | n/a |
| loop-20 | 470 ms | 10.0 ms | 0.0213 |

Spread:

| Workload | pi | ri-rustc |
|---|---|---|
| startup | 150 ms to 170 ms (mean 160 ms) | < 10 ms to < 10 ms (mean < 10 ms) |
| plain-answer | 280 ms to 300 ms (mean 290 ms) | < 10 ms to < 10 ms (mean < 10 ms) |
| one-tool | 300 ms to 310 ms (mean 305 ms) | < 10 ms to < 10 ms (mean < 10 ms) |
| loop-20 | 460 ms to 490 ms (mean 472 ms) | 10.0 ms to 10.0 ms (mean 10.0 ms) |

## CPU time, user + system (hyperfine, mean)

From the same timed runs as the wall-clock table, at microsecond resolution.

| Workload | pi | ri-rustc | ri-rustc / pi |
|---|---|---|---|
| startup | 171 ms | 0.78 ms | 0.00458 |
| plain-answer | 294 ms | 1.15 ms | 0.00392 |
| one-tool | 320 ms | 2.56 ms | 0.008 |
| loop-20 | 479 ms | 20.4 ms | 0.0425 |

Spread:

| Workload | pi | ri-rustc |
|---|---|---|
| startup | 163 ms to 182 ms (mean 171 ms) | 0.64 ms to 1.10 ms (mean 0.78 ms) |
| plain-answer | 287 ms to 298 ms (mean 294 ms) | 1.01 ms to 1.24 ms (mean 1.15 ms) |
| one-tool | 313 ms to 329 ms (mean 320 ms) | 2.31 ms to 2.86 ms (mean 2.56 ms) |
| loop-20 | 475 ms to 485 ms (mean 479 ms) | 19.5 ms to 21.1 ms (mean 20.4 ms) |

## Install footprint

Apparent size (the sum of file lengths). Shared system libraries such as libc are not counted for either harness.

| Harness | What is counted | Parts | Total | ratio to pi |
|---|---|---|---|---|
| pi | `@earendil-works/pi-coding-agent@1.10.0` (16264 files, with its dependencies) + the `node` binary | 118.8 MiB + 116.5 MiB | 235.3 MiB |  |
| ri-rustc | the `ri` binary | 1.0 MiB | 1.0 MiB | 0.00428 |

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
| plain-answer | pi | hyperfine | 20 | 20 | 20 | 0 | pass |
| plain-answer | ri-rustc | hyperfine | 20 | 20 | 20 | 0 | pass |
| plain-answer | pi | time | 10 | 10 | 10 | 0 | pass |
| plain-answer | ri-rustc | time | 10 | 10 | 10 | 0 | pass |
| one-tool | pi | hyperfine | 20 | 40 | 40 | 0 | pass |
| one-tool | ri-rustc | hyperfine | 20 | 40 | 40 | 0 | pass |
| one-tool | pi | time | 10 | 20 | 20 | 0 | pass |
| one-tool | ri-rustc | time | 10 | 20 | 20 | 0 | pass |
| loop-20 | pi | hyperfine | 20 | 420 | 420 | 0 | pass |
| loop-20 | ri-rustc | hyperfine | 20 | 420 | 420 | 0 | pass |
| loop-20 | pi | time | 10 | 210 | 210 | 0 | pass |
| loop-20 | ri-rustc | time | 10 | 210 | 210 | 0 | pass |

## Environment

| Item | Value |
|---|---|
| date_utc | 2026-12-18T20:29:16Z |
| cpu_model | Qualcomm (model 1) |
| cpu_cores | 12 |
| cpu_cores_usable | 12 |
| cpu_governor |  |
| memory_gib | 15.4 |
| kernel | 6.18.58.1-microsoft-standard-WSL2 |
| os | Debian GNU/Linux 12 (bookworm) |
| architecture | aarch64 |
| container | True |
| ci |  |
| load_average_at_start | 0.49, 0.6, 0.39 |
| hyperfine_version | 2.0.0 |
| gnu_time_version | time (GNU Time) UNKNOWN |
| python_version | 3.11.2 |
| node_version | v22.24.0 |
| pi_version | 1.10.0 |
| ri_version | ri-rustc: 0.0.1 |
| rustc_version | rustc 1.93.1 (01f6ddf75 2026-02-11) |
| git | commit: a7187c74e42f0d258535615d6db44416ccfb6fa1, dirty: True |
| harness_binaries | pi: pi, ri-rustc: ri |
