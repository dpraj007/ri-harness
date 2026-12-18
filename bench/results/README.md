# Benchmark results

Each folder is one run of the `bench` workflow on a GitHub-hosted x86-64 runner. `results.md` is the
full report and `results.json` holds the raw numbers. See [../README.md](../README.md) for what is
measured and how.

## 2026-12-18: reference build

Pi 1.10.0 against Ri compiled by `rustc` (the reference build). **These are not numbers for the
Rattle-built binary**, which does not exist yet; that build will be added as a third column.

Two runs, on different runner CPUs, so absolute times differ between them. The ratios agree:

| Workload | Wall-clock time, Ri / Pi (median) | Peak memory, Ri / Pi | CPU time, Ri / Pi |
|---|---|---|---|
| startup | 0.0067 and 0.0074 | 0.0252 and 0.0256 | 0.0049 and 0.0053 |
| plain-answer | 0.0068 and 0.0078 | 0.0228 and 0.0237 | 0.0043 and 0.0049 |
| one-tool | 0.0123 and 0.0135 | 0.0276 and 0.0287 | 0.0063 and 0.0070 |
| loop-20 | 0.0697 and 0.0655 | 0.0277 and 0.0281 | 0.0286 and 0.0272 |

A ratio of 0.01 means Ri needed one hundredth of what Pi needed.

- Run 1: [2026-12-18-reference-build-run1/results.md](2026-12-18-reference-build-run1/results.md), AMD EPYC 7763 64-Core Processor, commit `65837a05b242`
- Run 2: [2026-12-18-reference-build-run2/results.md](2026-12-18-reference-build-run2/results.md), AMD EPYC 9V74 80-Core Processor, commit `65837a05b242`
