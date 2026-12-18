#!/usr/bin/env python3
"""Print the request counters of a faux server started with --repeat (GET /stats) as JSON.

  stats.py PORT
"""

import json
import sys
import urllib.request


def main(argv):
    if len(argv) != 2:
        sys.stderr.write(__doc__)
        return 2
    url = f"http://127.0.0.1:{int(argv[1])}/stats"
    with urllib.request.urlopen(url, timeout=10) as response:
        counts = json.load(response)
    sys.stdout.write(json.dumps(counts, sort_keys=True) + "\n")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
