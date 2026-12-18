#!/usr/bin/env python3
"""Turn the raw files bench/run.sh collected into results.json and results.md.

  report.py RESULTS_DIR

RESULTS_DIR/raw holds hyperfine JSON exports (schema 2), GNU time -v outputs and the TSV and
JSON records run.sh wrote. Nothing is measured here.
"""

import glob
import json
import os
import re
import statistics
import sys

REFERENCE = "pi"
WORKLOAD_NOTES = {
    "startup": "`--version`: process start-up only, no server",
    "plain-answer": "1 request, one text reply",
    "one-tool": "2 requests, one bash tool call",
    "loop-20": "21 requests, 20 tool calls (bash, read, write, edit)",
}


# ---- loading ----------------------------------------------------------------------------------

def load_json(path):
    with open(path, "r", encoding="utf-8") as handle:
        return json.load(handle)


def load_tsv(path):
    if not os.path.exists(path):
        return []
    with open(path, "r", encoding="utf-8") as handle:
        return [line.rstrip("\n").split("\t") for line in handle if line.strip()]


def summary(values):
    values = [v for v in values if v is not None]
    if not values:
        return None
    return {
        "n": len(values),
        "mean": statistics.fmean(values),
        "stddev": statistics.stdev(values) if len(values) > 1 else 0.0,
        "median": statistics.median(values),
        "min": min(values),
        "max": max(values),
    }


def metric(measurement, name):
    entry = measurement.get(name)
    return entry.get("value") if isinstance(entry, dict) else None


def hyperfine_runs(raw, workload):
    """Per-harness lists of per-run measurements, pooled over every round."""
    runs = {}
    for path in sorted(glob.glob(os.path.join(raw, "hyperfine", f"{workload}-r*.json"))):
        doc = load_json(path)
        if doc.get("schema_version") != 2:
            raise SystemExit(f"report.py: {path} is not a hyperfine 2 export")
        for result in doc["results"]:
            name = result.get("name") or result["command"]
            for m in result["measurements"]:
                if m.get("exit_code", 0) != 0:
                    raise SystemExit(f"report.py: a run of {name} on {workload} exited {m['exit_code']}")
                user, system = metric(m, "time_user"), metric(m, "time_system")
                runs.setdefault(name, []).append({
                    "wall_s": metric(m, "time_wall_clock"),
                    "user_s": user,
                    "system_s": system,
                    "cpu_s": None if user is None or system is None else user + system,
                    "peak_rss_bytes": metric(m, "memory_peak_resident"),
                })
    return runs


GNU_TIME_FIELDS = {
    "User time (seconds)": "user_s",
    "System time (seconds)": "system_s",
    "Maximum resident set size (kbytes)": "max_rss_kb",
    "Minor (reclaiming a frame) page faults": "minor_faults",
    "Major (requiring I/O) page faults": "major_faults",
    "Voluntary context switches": "voluntary_cs",
    "Involuntary context switches": "involuntary_cs",
    "Exit status": "exit_status",
}


def parse_elapsed(text):
    seconds = 0.0
    for part in text.split(":"):
        seconds = seconds * 60 + float(part)
    return seconds


def gnu_time_run(path):
    run = {}
    with open(path, "r", encoding="utf-8") as handle:
        for line in handle:
            key, sep, value = line.strip().rpartition(": ")
            if not sep:
                continue
            if key in GNU_TIME_FIELDS:
                run[GNU_TIME_FIELDS[key]] = float(value) if "." in value else int(value)
            elif key.startswith("Elapsed (wall clock) time"):
                run["elapsed_s"] = parse_elapsed(value)
    if run.get("exit_status") != 0:
        raise SystemExit(f"report.py: {path}: the run did not exit 0")
    run["cpu_s"] = round(run["user_s"] + run["system_s"], 2)
    return run


def gnu_time_runs(raw, workload, harness):
    paths = glob.glob(os.path.join(raw, "time", workload, f"{harness}-*.txt"))
    paths.sort(key=lambda p: int(re.search(r"-(\d+)\.txt$", p).group(1)))
    return [gnu_time_run(p) for p in paths]


def collect(results_dir):
    raw = os.path.join(results_dir, "raw")
    config = load_json(os.path.join(raw, "config.json"))
    harnesses, workloads = config["harnesses"], config["workloads"]
    expected = {w: int(n) for w, n in load_tsv(os.path.join(raw, "workloads.tsv"))}
    results = {}
    for workload in workloads:
        pooled = hyperfine_runs(raw, workload)
        results[workload] = {}
        for harness in harnesses:
            runs = pooled.get(harness, [])
            gnu = gnu_time_runs(raw, workload, harness)
            results[workload][harness] = {
                "wall_clock_s": {**(summary([r["wall_s"] for r in runs]) or {}),
                                 "values": [r["wall_s"] for r in runs]},
                "hyperfine_cpu_s": summary([r["cpu_s"] for r in runs]),
                "hyperfine_user_s": summary([r["user_s"] for r in runs]),
                "hyperfine_system_s": summary([r["system_s"] for r in runs]),
                "hyperfine_peak_rss_bytes": summary([r["peak_rss_bytes"] for r in runs]),
                "gnu_time": {
                    "max_rss_kb": summary([r["max_rss_kb"] for r in gnu]),
                    "cpu_s": summary([r["cpu_s"] for r in gnu]),
                    "user_s": summary([r["user_s"] for r in gnu]),
                    "system_s": summary([r["system_s"] for r in gnu]),
                    "elapsed_s": summary([r["elapsed_s"] for r in gnu]),
                    "runs": gnu,
                },
            }
    checks = [dict(zip(("workload", "harness", "phase", "runs", "expected_requests", "served_requests",
                        "conversations", "exhausted", "status"), row))
              for row in load_tsv(os.path.join(raw, "checks.tsv"))]
    validation = [dict(zip(("workload", "harness", "status", "exit_code"), row))
                  for row in load_tsv(os.path.join(raw, "validation.tsv"))]
    orders = [dict(zip(("workload", "phase", "order"), row)) for row in load_tsv(os.path.join(raw, "orders.tsv"))]
    return {
        "schema_version": 1,
        "environment": load_json(os.path.join(raw, "environment.json")),
        "config": config,
        "workloads": {w: {"expected_requests": expected.get(w, 0), "description": WORKLOAD_NOTES.get(w, "")}
                      for w in workloads},
        "footprint": load_json(os.path.join(raw, "footprint.json")),
        "results": results,
        "ratios_to_pi": ratios(results, harnesses),
        "validation": validation,
        "request_checks": checks,
        "orders": orders,
    }


def ratio(value, reference):
    if value is None or reference in (None, 0) or value == 0:
        return None
    return value / reference


def pick(entry, *path):
    for key in path:
        if entry is None:
            return None
        entry = entry.get(key)
    return entry


def ratios(results, harnesses):
    """Each Ri build relative to Pi: below 1 means Ri needed less."""
    out = {}
    if REFERENCE not in harnesses:
        return out
    measures = {
        "wall_clock_mean": ("wall_clock_s", "mean"),
        "wall_clock_median": ("wall_clock_s", "median"),
        "peak_rss_median": ("gnu_time", "max_rss_kb", "median"),
        "cpu_median_gnu_time": ("gnu_time", "cpu_s", "median"),
        "cpu_mean_hyperfine": ("hyperfine_cpu_s", "mean"),
    }
    for workload, per_harness in results.items():
        ref = per_harness[REFERENCE]
        out[workload] = {
            harness: {name: ratio(pick(per_harness[harness], *path), pick(ref, *path))
                      for name, path in measures.items()}
            for harness in harnesses if harness != REFERENCE
        }
    return out


# ---- formatting -------------------------------------------------------------------------------

def ms(seconds):
    if seconds is None:
        return "n/a"
    value = seconds * 1000
    if value < 10:
        return f"{value:.2f} ms"
    if value < 100:
        return f"{value:.1f} ms"
    return f"{value:.0f} ms"


def mib(nbytes):
    return "n/a" if nbytes is None else f"{nbytes / (1024 * 1024):.1f} MiB"


def fmt_ratio(value):
    return "n/a" if value is None else f"{value:.3g}"


def table(header, rows):
    lines = ["| " + " | ".join(header) + " |", "|" + "|".join("---" for _ in header) + "|"]
    lines += ["| " + " | ".join(str(c) for c in row) + " |" for row in rows]
    return "\n".join(lines)


def others(harnesses):
    return [h for h in harnesses if h != REFERENCE] if REFERENCE in harnesses else []


def measure_tables(doc, title, getter, fmt, spread_getter, note, cell=None, median_getter=None):
    """One table of central values with Ri-to-Pi ratios (optionally also of medians), and one of
    the spread."""
    harnesses = doc["config"]["harnesses"]
    rows, spread_rows = [], []
    for workload in doc["config"]["workloads"]:
        per = doc["results"][workload]
        values = {h: getter(per[h]) for h in harnesses}
        row = [workload] + [cell(per[h]) if cell else fmt(values[h]) for h in harnesses]
        row += [fmt_ratio(ratio(values[h], values[REFERENCE])) for h in others(harnesses)]
        if median_getter:
            medians = {h: median_getter(per[h]) for h in harnesses}
            row += [fmt_ratio(ratio(medians[h], medians[REFERENCE])) for h in others(harnesses)]
        rows.append(row)
        spread_rows.append([workload] + [spread_getter(per[h]) for h in harnesses])
    suffix = " (mean)" if median_getter else ""
    header = ["Workload"] + harnesses + [f"{h} / {REFERENCE}{suffix}" for h in others(harnesses)]
    if median_getter:
        header += [f"{h} / {REFERENCE} (median)" for h in others(harnesses)]
    return "\n\n".join([f"## {title}", note, table(header, rows),
                        "Spread:", table(["Workload"] + harnesses, spread_rows)])


def wall_spread(entry):
    s = entry["wall_clock_s"]
    if not s.get("n"):
        return "n/a"
    return f"sd {ms(s['stddev'])} ({100 * s['stddev'] / s['mean']:.1f}%), median {ms(s['median'])}, {ms(s['min'])} to {ms(s['max'])}"


def range_spread(summ, fmt):
    if not summ:
        return "n/a"
    return f"{fmt(summ['min'])} to {fmt(summ['max'])} (mean {fmt(summ['mean'])})"


def gnu_cpu(value):
    if value is None:
        return "n/a"
    return "< 10 ms" if value == 0 else ms(value)


def render(doc):
    env, cfg = doc["environment"], doc["config"]
    harnesses = cfg["harnesses"]
    parts = [
        "# Harness overhead: Pi versus Ri",
        f"Run on {env['date_utc']}, commit `{env['git']['commit'][:12]}`"
        + (" (with local changes)" if env["git"].get("dirty") else "")
        + f", {env['cpu_model']} ({env['architecture']}, {env['cpu_cores']} cores). "
        f"Harnesses: {', '.join(harnesses)}. Wall clock: {cfg['runs']} timed runs per harness and workload "
        f"in {cfg['rounds']} rounds of {cfg['runs_per_round']} (plus {cfg['warmup_per_round']} warm-up runs per round), "
        f"harness order shuffled every round (seed {cfg['seed']}). "
        f"Memory and CPU: {cfg['time_runs']} GNU time runs per harness and workload, interleaved.",
        HOW_TO_READ,
        "## Workloads",
        table(["Workload", "What it does"], [[w, WORKLOAD_NOTES.get(w, "")] for w in cfg["workloads"]]),
        measure_tables(doc, "Wall-clock time (hyperfine, mean ± sd)",
                       lambda e: e["wall_clock_s"].get("mean"),
                       ms, wall_spread,
                       "Mean of all timed runs, from process start to exit. The ratio columns divide the "
                       "mean (or median) by Pi's: below 1 means faster than Pi. When the two ratios disagree, "
                       "the times are not normally distributed (for example a few slow runs): look at the "
                       "spread before quoting either.",
                       cell=lambda e: f"{ms(e['wall_clock_s'].get('mean'))} ± {ms(e['wall_clock_s'].get('stddev'))}",
                       median_getter=lambda e: e["wall_clock_s"].get("median")),
        measure_tables(doc, f"Peak resident memory (GNU time, median of {cfg['time_runs']})",
                       lambda e: kb_to_bytes(pick(e, "gnu_time", "max_rss_kb", "median")),
                       mib, lambda e: range_spread(bytes_summary(pick(e, "gnu_time", "max_rss_kb")), mib),
                       "Maximum resident set size of the largest process in the run (the harness itself; "
                       "tool subprocesses are much smaller)."),
        measure_tables(doc, f"CPU time, user + system (GNU time, median of {cfg['time_runs']})",
                       lambda e: pick(e, "gnu_time", "cpu_s", "median"),
                       gnu_cpu, lambda e: range_spread(pick(e, "gnu_time", "cpu_s"), gnu_cpu),
                       "Includes the CPU time of tool subprocesses (bash and what it runs). GNU time reports "
                       "in steps of 10 ms, so small values are coarse; the next table has finer resolution."),
        measure_tables(doc, "CPU time, user + system (hyperfine, mean)",
                       lambda e: pick(e, "hyperfine_cpu_s", "mean"),
                       ms, lambda e: range_spread(e["hyperfine_cpu_s"], ms),
                       "From the same timed runs as the wall-clock table, at microsecond resolution."),
        footprint_section(doc),
        checks_section(doc),
        environment_section(env),
    ]
    return "\n\n".join(parts) + "\n"


def kb_to_bytes(kb):
    return None if kb is None else kb * 1024


def bytes_summary(summ):
    if not summ:
        return None
    return {k: (v * 1024 if k in ("mean", "median", "min", "max", "stddev") else v) for k, v in summ.items()}


def footprint_section(doc):
    foot, harnesses = doc["footprint"], doc["config"]["harnesses"]
    rows = []
    for harness in harnesses:
        entry = foot[harness]
        if entry["kind"] == "binary":
            what = "the `ri` binary"
            parts = mib(entry["binary_bytes"])
        else:
            what = f"`{entry['package']}` ({entry['package_files']} files, with its dependencies) + the `node` binary"
            parts = f"{mib(entry['package_bytes'])} + {mib(entry['node_bytes'])}"
        rows.append([harness, what, parts, mib(entry["total_bytes"]),
                     fmt_ratio(ratio(entry["total_bytes"], foot[REFERENCE]["total_bytes"]))
                     if REFERENCE in foot and harness != REFERENCE else ""])
    return "\n\n".join([
        "## Install footprint",
        "Apparent size (the sum of file lengths). Shared system libraries such as libc are not counted for "
        "either harness.",
        table(["Harness", "What is counted", "Parts", "Total", f"ratio to {REFERENCE}"], rows),
    ])


def checks_section(doc):
    validation = table(["Workload", "Harness", "Result", "Exit code"],
                       [[v["workload"], v["harness"], v["status"], v["exit_code"]] for v in doc["validation"]])
    checks = table(["Workload", "Harness", "Phase", "Runs (incl. warm-up)", "Requests expected", "Requests served",
                    "Exhausted", "Result"],
                   [[c["workload"], c["harness"], c["phase"], c["runs"], c["expected_requests"],
                     c["served_requests"], c["exhausted"], c["status"]] for c in doc["request_checks"]])
    return "\n\n".join([
        "## Validity checks",
        "Before timing, one run of each harness on each workload was checked with `tests/faux/check.py` "
        "(request count, exact stdout, exit code, files left behind). `startup` only needs exit code 0 and "
        "a version on stdout.",
        validation,
        "After timing, the requests the faux server answered were compared with runs × the scenario's "
        "request count. Every run also had to exit 0.",
        checks,
    ])


def environment_section(env):
    rows = []
    for key, value in env.items():
        if isinstance(value, dict):
            value = ", ".join(f"{k}: {v}" for k, v in value.items())
        elif isinstance(value, list):
            value = ", ".join(str(v) for v in value)
        rows.append([key, "" if value is None else str(value).replace("|", "\\|")])
    return "## Environment\n\n" + table(["Item", "Value"], rows)


HOW_TO_READ = """## How to read this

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
  rejected instead of looking fast."""


def main(argv):
    if len(argv) != 2:
        sys.stderr.write(__doc__)
        return 2
    doc = collect(argv[1])
    with open(os.path.join(argv[1], "results.json"), "w", encoding="utf-8", newline="\n") as handle:
        json.dump(doc, handle, indent=2)
        handle.write("\n")
    with open(os.path.join(argv[1], "results.md"), "w", encoding="utf-8", newline="\n") as handle:
        handle.write(render(doc))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
