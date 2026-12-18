#!/usr/bin/env python3
"""Compare a run of ri with the recording of the real Pi for the same scenario.

  compare-ri.py PI_GOLDEN_DIR RI_RUN_DIR

Both directories hold requests.jsonl, stdout.txt, stderr.txt, exit_code.txt and
workdir_after.json. Everything must be identical except for the differences listed below,
which are deliberate and documented in crates/ri_agent:

  system prompt   Pi's text with the <docs> section removed, "inside pi," replaced by
                  "inside ri," and "PI_*" replaced by "RI_*" must equal ri's text.
  model line      the system prompt's <model> section names the model; Pi was recorded with a
                  display name ("Claude Faux 1"), ri has only the id, so that section is
                  compared after mapping Pi's wording to ri's.
  headers         not compared (ri sends its own user agent and API version).

Prints one PASS/FAIL line per check; exits 1 if any check fails.
"""

import json
import os
import re
import sys


def read_text(directory, name):
    with open(os.path.join(directory, name), "r", encoding="utf-8", newline="") as handle:
        return handle.read()


def requests_of(directory):
    return [json.loads(line) for line in read_text(directory, "requests.jsonl").splitlines() if line]


def pi_system_as_ri(text):
    """Apply the documented differences to Pi's system prompt text."""
    text = re.sub(r"<docs>\n.*?\n</docs>\n\n", "", text, flags=re.S)
    text = text.replace("running inside pi, a coding agent harness", "running inside ri, a coding agent harness")
    text = text.replace("PI_* environment variables", "RI_* environment variables")
    # Pi: "You are powered by the model Claude Faux 1 (id: claude-faux-1, provider: anthropic)."
    # ri has no separate display name, and Pi words that case as "(provider: X)".
    text = re.sub(
        r"You are powered by the model [^\n]*? \(id: ([^,]+), provider: ([^)]+)\)\.",
        r"You are powered by the model \1 (provider: \2).",
        text,
    )
    return text


def first_difference(left, right):
    if left == right:
        return ""
    limit = min(len(left), len(right))
    index = next((i for i in range(limit) if left[i] != right[i]), limit)
    return f"first difference at {index}: pi {left[max(0, index - 60):index + 80]!r} vs ri {right[max(0, index - 60):index + 80]!r}"


def compare_body(pi_body, ri_body):
    """Yield (label, ok, detail) for one request body."""
    yield ("top-level fields", list(pi_body.keys()) == list(ri_body.keys()),
           f"pi {list(pi_body.keys())} vs ri {list(ri_body.keys())}")
    for key in pi_body:
        if key == "system" or key not in ri_body:
            continue
        left = json.dumps(pi_body[key], ensure_ascii=False)
        right = json.dumps(ri_body[key], ensure_ascii=False)
        yield (key, left == right, first_difference(left, right))

    pi_system, ri_system = pi_body.get("system"), ri_body.get("system")
    shape_ok = (isinstance(pi_system, list) and isinstance(ri_system, list) and len(pi_system) == len(ri_system) == 1
                and {k: v for k, v in pi_system[0].items() if k != "text"} == {k: v for k, v in ri_system[0].items() if k != "text"})
    yield ("system block shape", shape_ok, f"pi {pi_system!r:.200} vs ri {ri_system!r:.200}")
    if shape_ok:
        expected = pi_system_as_ri(pi_system[0]["text"])
        yield ("system text", expected == ri_system[0]["text"], first_difference(expected, ri_system[0]["text"]))


def checks(pi_dir, ri_dir):
    pi_requests, ri_requests = requests_of(pi_dir), requests_of(ri_dir)
    yield ("request count", len(pi_requests) == len(ri_requests), f"pi {len(pi_requests)} vs ri {len(ri_requests)}")
    for index, (pi_request, ri_request) in enumerate(zip(pi_requests, ri_requests), start=1):
        yield (f"request {index} method and path",
               (pi_request["method"], pi_request["path"]) == (ri_request["method"], ri_request["path"]),
               f"pi {pi_request['method']} {pi_request['path']} vs ri {ri_request['method']} {ri_request['path']}")
        for label, ok, detail in compare_body(pi_request["body"], ri_request["body"]):
            yield (f"request {index} {label}", ok, detail)
    for name in ("stdout.txt", "stderr.txt", "exit_code.txt", "workdir_after.json"):
        left, right = read_text(pi_dir, name), read_text(ri_dir, name)
        yield (name, left == right, first_difference(left, right))


def main(argv):
    if len(argv) != 3:
        sys.stderr.write(__doc__)
        return 2
    scenario = os.path.basename(os.path.normpath(argv[1]))
    failed = total = 0
    for label, ok, detail in checks(argv[1], argv[2]):
        total += 1
        if not ok:
            failed += 1
            print(f"FAIL {scenario}: {label} -- {detail}")
    print(f"{'FAIL' if failed else 'PASS'} {scenario}: {total - failed}/{total} comparisons with the Pi recording match")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
