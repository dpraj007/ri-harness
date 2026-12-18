#!/usr/bin/env python3
"""Describe the machine and tool versions a benchmark ran with, as JSON on stdout.

  envinfo.py --repo DIR --hyperfine VERSION --harness NAME=BINARY=VERSION ...
"""

import argparse
import datetime
import json
import os
import platform
import subprocess
import sys


def run(args, cwd=None):
    """First line of a command's stdout, or None if it cannot be run."""
    try:
        out = subprocess.run(args, cwd=cwd, capture_output=True, text=True, timeout=30, check=True).stdout
    except (OSError, subprocess.SubprocessError):
        return None
    lines = out.strip().splitlines()
    return lines[0].strip() if lines else ""


def read(path):
    try:
        with open(path, "r", encoding="utf-8", errors="replace") as handle:
            return handle.read()
    except OSError:
        return ""


def key_values(text, sep=":"):
    pairs = {}
    for line in text.splitlines():
        if sep in line:
            key, value = line.split(sep, 1)
            pairs.setdefault(key.strip(), value.strip())
    return pairs


def run_all(args):
    """A command's whole stdout, or None if it cannot be run."""
    try:
        return subprocess.run(args, capture_output=True, text=True, timeout=30, check=True).stdout
    except (OSError, subprocess.SubprocessError):
        return None


def cpu_model():
    model = key_values(read("/proc/cpuinfo")).get("model name")
    if model:
        return model
    # Arm machines often have no "model name"; lscpu decodes the vendor and part instead.
    lscpu = key_values(run_all(["lscpu"]) or "")
    name = lscpu.get("Model name", "")
    vendor = lscpu.get("Vendor ID", "")
    if name and name != "-":
        return f"{vendor} {name}".strip()
    return f"{vendor} (model {lscpu.get('Model', '?')})".strip() if vendor else "unknown"


def memory_gib():
    total = key_values(read("/proc/meminfo")).get("MemTotal", "")
    try:
        return round(int(total.split()[0]) / (1024 * 1024), 1)
    except (ValueError, IndexError):
        return None


def os_name():
    return key_values(read("/etc/os-release"), "=").get("PRETTY_NAME", "").strip('"') or platform.system()


def git_info(repo):
    git = ["git", "-C", repo, "-c", "safe.directory=*"]
    commit = run(git + ["rev-parse", "HEAD"])
    dirty = run_all(git + ["status", "--porcelain", "--untracked-files=no"])
    return {"commit": commit or "unknown", "dirty": bool(dirty.strip()) if dirty is not None else None}


def main(argv):
    parser = argparse.ArgumentParser()
    parser.add_argument("--repo", required=True)
    parser.add_argument("--hyperfine", required=True)
    parser.add_argument("--harness", action="append", default=[], help="NAME=BINARY=VERSION")
    args = parser.parse_args(argv)

    harnesses = {}
    for item in args.harness:
        name, binary, version = item.split("=", 2)
        harnesses[name] = {"version": version, "binary": os.path.basename(binary)}
    try:
        usable = len(os.sched_getaffinity(0))
    except (AttributeError, OSError):
        usable = None
    governor = read("/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor").strip() or None
    info = {
        "date_utc": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "cpu_model": cpu_model(),
        "cpu_cores": os.cpu_count(),
        "cpu_cores_usable": usable,
        "cpu_governor": governor,
        "memory_gib": memory_gib(),
        "kernel": platform.release(),
        "os": os_name(),
        "architecture": platform.machine(),
        "container": os.path.exists("/.dockerenv") or os.path.exists("/run/.containerenv"),
        "ci": "github-actions" if os.environ.get("GITHUB_ACTIONS") == "true" else None,
        "load_average_at_start": [round(x, 2) for x in os.getloadavg()],
        "hyperfine_version": args.hyperfine,
        "gnu_time_version": run(["/usr/bin/time", "--version"]),
        "python_version": platform.python_version(),
        "node_version": run(["node", "--version"]),
        "pi_version": harnesses.get("pi", {}).get("version"),
        "ri_version": {name: h["version"] for name, h in harnesses.items() if name.startswith("ri-")},
        # Run in the repository, so rust-toolchain.toml selects the pinned release used for ri-rustc.
        "rustc_version": run(["rustc", "--version"], cwd=args.repo),
        "git": git_info(args.repo),
        "harness_binaries": {name: h["binary"] for name, h in harnesses.items()},
    }
    json.dump(info, sys.stdout, indent=2)
    sys.stdout.write("\n")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
