# Benchmark: harness overhead, Pi versus Ri

This directory measures how much time, memory and disk an agent **harness** costs. The model is not
measured. Pi and Ri do identical work against the same scripted fake Anthropic server
(`tests/faux/server.py`), which answers at once, so whatever time is left belongs to the harness:
starting up, building requests, parsing the response stream, running tools and printing output.

| Harness | What runs |
|---|---|
| `pi` | The real Pi CLI (`@earendil-works/pi-coding-agent`, the version pinned in `tests/faux/Dockerfile`) on Node 22, with exactly the flags and isolated environment of `tests/faux/run-pi.sh`. |
| `ri-rustc` | Ri built by cargo with the Rust release pinned in `rust-toolchain.toml`, run exactly as `tests/faux/run-ri.sh` runs it. |
| `ri-rattle` | Ri built by Rattle from the same sources, with the same flags. Optional: included only when `RI_RATTLE_BIN` names an existing file. |

## Workloads

| Workload | Scenario | Requests | What it exercises |
|---|---|---|---|
| `startup` | none | 0 | `<harness> --version`: process start-up only. |
| `plain-answer` | `tests/faux/scenarios/plain-answer.json` | 1 | One request and one text reply: start-up plus one round trip. |
| `one-tool` | `tests/faux/scenarios/one-tool.json` | 2 | One `bash` tool call between two requests. |
| `loop-20` | `tests/faux/scenarios/loop-20.json` | 21 | The agent loop: 20 turns with one cheap tool call each (`bash`, `read`, `write`, `edit`). |

## Measures

| Measure | Tool | Reported |
|---|---|---|
| Wall-clock time | hyperfine 2.x, without a shell (`-N`) | mean, standard deviation, median, min, max over all timed runs |
| CPU time (user + system) | hyperfine, from the same runs | mean, at microsecond resolution |
| Peak resident memory | GNU `/usr/bin/time -v` | median over `BENCH_TIME_RUNS` runs, with min and max |
| CPU time (user + system) | GNU `/usr/bin/time -v` | median, with min and max (10 ms resolution) |
| Install footprint | file sizes | Ri: the binary. Pi: its npm package directory with the dependencies npm put inside it, plus the `node` binary, reported separately and summed. |

Every table has one row per workload, one column per harness and an Ri-to-Pi ratio: below 1 means
Ri needed less.

## Fairness and validity rules

- **Same machine, same server.** Every harness runs on the same machine, in the same job, against
  the same fake server implementation with zero artificial delay (`--chunk-delay-ms 0`).
- **Interleaved order.** hyperfine runs the commands it is given one after the other, so the timed
  runs are split into `BENCH_ROUNDS` rounds, and the harness order is shuffled for every round. The
  GNU time runs are interleaved run by run, again in shuffled order. The seed and every order used
  are recorded in the results.
- **Fresh state.** Every run, timed or not, starts from a fresh copy of its run directory: the
  scenario's prepared files in `work/`, an empty `HOME`, and for Pi a fresh agent directory with
  only `models.json`. The copy is made by hyperfine's `--prepare` step, outside the timed region.
- **Same place on disk.** Each Ri build is run from a copy in one local scratch directory, so where a
  build happens to live (a cache volume, a download directory) cannot favour one of them. In a
  test with two copies of the same binary, the two agreed to within about 2%.
- **No input, no output.** stdin is `/dev/null`, stdout and stderr go to `/dev/null`.
- **Identical commands.** The timed command is the one `tests/faux/run-*.sh` runs (`env -i` with the
  same variables, the same flags), except that the working directory is set with `env -C` instead
  of `cd` and the `timeout` wrapper is left out. Before timing, hyperfine is made to run a program
  that prints its arguments, to prove that it splits the command back into exactly the arguments
  that were validated.
- **Validate before timing.** One run of each harness on each workload, against a logging fake
  server, must pass `tests/faux/check.py` (request count, exact stdout, exit code and the files left
  behind). For `startup`, exit code 0 and a version on stdout. A failure aborts the benchmark with
  a message and no numbers are written.
- **Count after timing.** During timing, each harness has its own fake server in repeat mode. After
  each phase, the requests that server answered must equal runs (warm-up runs included) × the
  scenario's request count, with one new conversation per run and no request beyond the script.
  hyperfine also fails if any run exits non-zero. A harness that stops early cannot look fast.
- **No network.** Pi runs with `PI_OFFLINE=1` and `--offline`; the local container runs with
  `--network none`.

### Why the fake server uses TCP_NODELAY in repeat mode

The fake server writes each server-sent event separately. With Nagle's algorithm on, a client that
keeps its connection alive, as Pi does, waits for its own delayed ACK, about 40 ms, on every
response. Ri opens a new connection for each request and mostly escapes this. In a test run this
artefact made up three quarters of Pi's `loop-20` time. It is a property of the fake server, not
of either harness, so the server's `--repeat` mode turns Nagle's algorithm off. The default mode
used for the recordings is unchanged.

## Run it

### Locally, in a container (development numbers only)

You need Docker. From the repository root:

```sh
bash bench/docker.sh                    # full run, results in bench/results/latest/
BENCH_RUNS=10 bash bench/docker.sh      # quicker
```

`bench/docker.sh` builds `bench/Dockerfile` (Node 22, the pinned Pi, GNU time, hyperfine and the
pinned Rust release), builds `ri` with cargo into the named volume `ri-cargo-target`, and runs
`bench/run.sh` in a container without network. Run directories live in the container's `/tmp`,
never on a bind mount. On Windows, run it from Git Bash.

To benchmark a Rattle build as well, put the binary somewhere under the repository and pass its
path inside the container: `RI_RATTLE_BIN=/work/path/to/ri bash bench/docker.sh`.

### Directly on a Linux machine

```sh
cargo build --release -p ri
PI_BIN=pi RI_BIN=target/release/ri bash bench/run.sh
```

This needs Python 3, hyperfine 2.x, GNU time at `/usr/bin/time`, GNU coreutils 8.28 or later
(`env -C`), and Node 22 with the pinned Pi.

### In CI

Run the `bench` workflow (`.github/workflows/bench.yml`) by hand from the Actions tab. It runs on
`ubuntu-24.04` (x86-64, the architecture Rattle targets), installs the tools, builds `ri`, and
writes `results.md` to the job summary. The results directory is uploaded as the artifact
`bench-results-<run id>`. Inputs:

| Input | Meaning |
|---|---|
| `rattle_ri` | Optional Rattle-built `ri`: an https URL, or `TAG/ASSET` of a release of this repository. A bare binary, `.tar.gz` or `.tar.zst` holding a file named `ri`. Empty: no `ri-rattle` column. |
| `rattle_ri_sha256` | Optional SHA-256 the download must match. |
| `runs` | Timed runs per harness and workload (default 30). |
| `time_runs` | GNU time runs per harness and workload (default 10). |

### Settings

| Variable | Default | Meaning |
|---|---|---|
| `PI_BIN` | `pi` | The Pi CLI. |
| `RI_BIN` | `ri` | Ri built by cargo. |
| `RI_RATTLE_BIN` | unset | Ri built by Rattle. |
| `BENCH_RUNS` | 30 | Timed runs per harness and workload, rounded up to a multiple of `BENCH_ROUNDS`. |
| `BENCH_ROUNDS` | 5 | Rounds the timed runs are split into, each with a new harness order. |
| `BENCH_WARMUP` | 2 | Warm-up runs per harness at the start of each round (not timed). |
| `BENCH_TIME_RUNS` | 10 | GNU time runs per harness and workload. |
| `BENCH_WORKLOADS` | all four | A subset, separated by spaces. |
| `BENCH_HARNESSES` | all available | A subset, separated by spaces. Without it, both `pi` and `ri-rustc` are required. |
| `BENCH_OUT` | `bench/results/latest` | The results directory. It is replaced on success. |
| `BENCH_SEED` | random | Seed for the harness order. |
| `BENCH_TMP` | `/tmp` | Where run directories are made. Use a local disk. |

## Results

`BENCH_OUT` holds:

- `results.md`: the report, with a "how to read this" section, one table per measure, the spread,
  the validity checks and the environment.
- `results.json`: every number, including each timed run, the per-run GNU time records, the ratios,
  the checks, the harness orders and an `environment` block (CPU model, cores, memory, kernel, OS,
  architecture, tool versions, UTC date, git commit).
- `raw/`: the hyperfine JSON exports, the GNU time outputs, the validation runs and the records the
  report is built from.

`bench/results/` is ignored by git. Official numbers come from the CI workflow's artifact.
`bench/sample-report.md` shows what a report looks like; its numbers come from a development
container and are not results.

## Known limitations

- **Numbers from different machines must not be compared with each other**, not even two runs of
  the workflow on different hosted runners. Compare harnesses within one results file.
- **Hosted runners are shared machines.** Other tenants cause noise, and CPU frequency is not
  controlled. The interleaved order spreads this noise over every harness instead of one; the
  standard deviation and the min-to-max range show how much there was. If two runs of the workflow
  disagree by more than the spread, trust neither.
- **Start-up times near a millisecond** are close to the resolution of process timing and are
  affected by fork and exec costs of the machine; read the `startup` ratio as an order of magnitude.
- **GNU time reports CPU time in steps of 10 ms.** Values below that show as "< 10 ms". Use the
  hyperfine CPU table for small values.
- **Peak memory is the largest single process**, normally the harness itself; tool subprocesses and
  the fake server are not added.
- **The fake server is part of every number.** It is a Python process on the same machine, so its
  time is included equally for each harness, and it competes with the harness for CPU. It does
  less work per request than a real network round trip, so in real use the harness's share of the
  total is smaller than here.
- **Tool times are real.** `one-tool` and `loop-20` include running `bash` and small file
  operations, as an agent loop would. How a harness runs tools (e.g. how quickly it notices that a
  child process has finished) is part of what is measured.
- **Warm caches.** Each run starts from fresh directories, but not from a cold machine: the
  operating system's file cache is warm after the warm-up runs, and Node keeps a compile cache
  for Pi in the temporary directory (`node-compile-cache`), outside the run directories. Both are
  what a user who runs the harness repeatedly gets; the very first run after installing is slower
  and is not measured.
- **Some runs are bimodal.** A harness that sometimes waits on a timer (for example while
  noticing that a tool's child process has exited) has a mean well above its median. The
  wall-clock table shows both ratios; when they disagree, read the spread before quoting either.
- **Footprint** counts apparent file sizes. Shared system libraries (libc and the like) are not
  counted for either harness; Node's binary is counted for Pi because Pi cannot run without it.
- **Local container numbers** (for example on an Arm laptop through Docker Desktop) are only a
  smoke test of the benchmark itself.
