#!/usr/bin/env python3
"""Run directories for the benchmark.

  workdir.py template SCENARIO DEST [--models-port PORT]
      Create DEST/work (the scenario's prepared files), DEST/home (empty) and DEST/agent.
      With --models-port, DEST/agent/models.json points Pi at the faux server on that port,
      exactly as tests/faux/run-pi.sh writes it. SCENARIO may be "-" for no files (start-up).
  workdir.py snapshot WORK DEST_JSON
      Write every file left in WORK as path -> content (the format check.py reads).
  workdir.py field SCENARIO KEY
      Print a scenario field: "prompt" or "requests" (the expected request count).
"""

import argparse
import json
import os
import sys

# The model Pi's recordings were made with; see tests/faux/run-pi.sh.
MODEL_ID = "claude-faux-1"
MODEL_NAME = "Claude Faux 1"


def load(path):
    with open(path, "r", encoding="utf-8") as handle:
        return json.load(handle)


def models_json(port):
    return {
        "providers": {
            "anthropic": {
                "baseUrl": f"http://127.0.0.1:{port}",
                "api": "anthropic-messages",
                "models": [{
                    "id": MODEL_ID,
                    "name": MODEL_NAME,
                    "reasoning": True,
                    "input": ["text", "image"],
                    "contextWindow": 200000,
                    "maxTokens": 32000,
                    "cost": {"input": 0, "output": 0, "cacheRead": 0, "cacheWrite": 0},
                }],
            }
        }
    }


def make_template(scenario_path, dest, models_port):
    files = {} if scenario_path == "-" else load(scenario_path).get("files", {})
    for sub in ("work", "home", "agent"):
        os.makedirs(os.path.join(dest, sub), exist_ok=False)
    for rel, content in files.items():
        path = os.path.join(dest, "work", rel)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w", encoding="utf-8", newline="") as handle:
            handle.write(content)
    if models_port is not None:
        with open(os.path.join(dest, "agent", "models.json"), "w", encoding="utf-8", newline="\n") as handle:
            json.dump(models_json(models_port), handle, indent=2)
            handle.write("\n")


def snapshot(work, dest):
    files = {}
    for root, _dirs, names in os.walk(work):
        for name in names:
            path = os.path.join(root, name)
            with open(path, "rb") as handle:
                files[os.path.relpath(path, work)] = handle.read().decode("utf-8", errors="replace")
    with open(dest, "w", encoding="utf-8", newline="\n") as handle:
        json.dump(dict(sorted(files.items())), handle, indent=2, ensure_ascii=False)
        handle.write("\n")


def field(scenario_path, key):
    scenario = load(scenario_path)
    if key == "prompt":
        return scenario["prompt"]
    if key == "requests":
        return str(scenario["expect"]["requests"])
    raise SystemExit(f"workdir.py: unknown field {key!r}")


def main(argv):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="command", required=True)
    template = sub.add_parser("template")
    template.add_argument("scenario")
    template.add_argument("dest")
    template.add_argument("--models-port", type=int)
    snap = sub.add_parser("snapshot")
    snap.add_argument("work")
    snap.add_argument("dest")
    fld = sub.add_parser("field")
    fld.add_argument("scenario")
    fld.add_argument("key")
    args = parser.parse_args(argv)

    if args.command == "template":
        make_template(args.scenario, args.dest, args.models_port)
    elif args.command == "snapshot":
        snapshot(args.work, args.dest)
    else:
        sys.stdout.write(field(args.scenario, args.key))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
