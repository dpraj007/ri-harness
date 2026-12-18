#!/usr/bin/env python3
"""Check a recorded run against its scenario's `expect` block.

  check.py SCENARIO.json RUN_DIR

RUN_DIR holds requests.jsonl, stdout.txt, stderr.txt, exit_code.txt and workdir_after.json
as written by run-pi.sh. Prints one PASS/FAIL line per check; exits 1 if any check fails.
"""

import json
import os
import sys


def read_text(run_dir, name):
    with open(os.path.join(run_dir, name), "r", encoding="utf-8", newline="") as handle:
        return handle.read()


def checks_for(expect, run_dir):
    """Yield (label, ok, detail) for every expectation present in the scenario."""
    lines = [json.loads(line) for line in read_text(run_dir, "requests.jsonl").splitlines() if line]
    message_requests = [r for r in lines if r.get("method") == "POST" and r.get("path") == "/v1/messages"]
    yield ("requests", len(message_requests) == expect["requests"] and len(lines) == expect["requests"],
           f"expected {expect['requests']}, got {len(message_requests)} (all requests: {len(lines)})")

    exit_code = int(read_text(run_dir, "exit_code.txt").strip())
    yield ("exit_code", exit_code == expect["exit_code"], f"expected {expect['exit_code']}, got {exit_code}")

    stdout = read_text(run_dir, "stdout.txt")
    yield ("stdout", stdout == expect["stdout"], f"expected {expect['stdout']!r}, got {stdout!r}")

    if "stderr_contains" in expect:
        stderr = read_text(run_dir, "stderr.txt")
        yield ("stderr", expect["stderr_contains"] in stderr,
               f"expected to contain {expect['stderr_contains']!r}, got {stderr!r}")

    files = json.loads(read_text(run_dir, "workdir_after.json"))
    for rel, content in expect.get("files", {}).items():
        actual = files.get(rel)
        yield (f"file {rel}", actual == content, f"expected {content!r}, got {actual!r}")
    for rel in expect.get("files_absent", []):
        yield (f"absent {rel}", rel not in files, f"{rel} should not exist")


def main(argv):
    if len(argv) != 3:
        sys.stderr.write(__doc__)
        return 2
    with open(argv[1], "r", encoding="utf-8") as handle:
        scenario = json.load(handle)
    failed = 0
    for label, ok, detail in checks_for(scenario["expect"], argv[2]):
        print(f"{'PASS' if ok else 'FAIL'} {scenario['name']}: {label}" + ("" if ok else f" -- {detail}"))
        failed += 0 if ok else 1
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
