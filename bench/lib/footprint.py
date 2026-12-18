#!/usr/bin/env python3
"""Install footprint of each harness, as JSON on stdout.

  footprint.py --path HARNESS_PATH --harness NAME=BINARY ...

Ri: the size of its one binary. Pi: the size of its installed npm package directory, including
the dependencies npm installed inside it, and separately the size of the node binary it runs on.
Sizes are apparent sizes (the sum of file lengths), so they do not depend on the file system's
block size. Shared system libraries (libc and the like) are not counted for either.
"""

import argparse
import json
import os
import shutil
import stat
import sys


def tree_size(root):
    """Total length and count of the regular files under root; symlinks are not followed."""
    total = files = 0
    for directory, _dirs, names in os.walk(root):
        for name in names:
            info = os.lstat(os.path.join(directory, name))
            if stat.S_ISREG(info.st_mode):
                total += info.st_size
                files += 1
    return total, files


def package_root(binary):
    """The npm package directory: walk up from the resolved CLI script to the nearest package.json."""
    directory = os.path.dirname(os.path.realpath(binary))
    while directory != os.path.dirname(directory):
        if os.path.isfile(os.path.join(directory, "package.json")):
            return directory
        directory = os.path.dirname(directory)
    raise SystemExit(f"footprint.py: no package.json above {binary}")


def pi_footprint(binary, search_path):
    root = package_root(binary)
    with open(os.path.join(root, "package.json"), "r", encoding="utf-8") as handle:
        package = json.load(handle)
    package_bytes, package_files = tree_size(root)
    node = shutil.which("node", path=search_path)
    if node is None:
        raise SystemExit("footprint.py: node not found on the harness PATH")
    node_bytes = os.path.getsize(os.path.realpath(node))
    return {
        "kind": "npm package + node",
        "package": f"{package.get('name')}@{package.get('version')}",
        "package_bytes": package_bytes,
        "package_files": package_files,
        "node_bytes": node_bytes,
        "total_bytes": package_bytes + node_bytes,
    }


def binary_footprint(binary):
    size = os.path.getsize(os.path.realpath(binary))
    return {"kind": "binary", "binary_bytes": size, "total_bytes": size}


def main(argv):
    parser = argparse.ArgumentParser()
    parser.add_argument("--path", required=True, help="the PATH the harnesses run with")
    parser.add_argument("--harness", action="append", default=[], help="NAME=BINARY")
    args = parser.parse_args(argv)
    result = {}
    for item in args.harness:
        name, binary = item.split("=", 1)
        result[name] = pi_footprint(binary, args.path) if name == "pi" else binary_footprint(binary)
    json.dump(result, sys.stdout, indent=2)
    sys.stdout.write("\n")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
