#!/usr/bin/env python3
"""Replace volatile, machine-specific text in recorded Pi outputs with stable placeholders.

Works on raw text so that everything not matched stays byte-for-byte as Pi produced it
(JSON key order, spacing and escapes included). The rules are listed in README.md.

  normalize.py --replace OLD=NEW ... --in-dir RAW --out-dir OUT FILE...
"""

import argparse
import os
import re
import sys

# Rules applied after the literal --replace pairs. Each is (pattern, replacement).
REGEX_RULES = [
    # Pi's User-Agent carries the Node version and CPU architecture of the recording host.
    (re.compile(r"(pi/[0-9][^ ]* \([a-z0-9]+; )node/v[0-9.]+; [a-z0-9_]+\)"),
     r"\1node/<NODE_VERSION>; <ARCH>)"),
    # Spill files for truncated bash output: <tmpdir>/pi-bash-<16 hex>.log
    (re.compile(r"pi-bash-[0-9a-f]{16}\.log"), "pi-bash-<HEX>.log"),
]


def parse_args(argv):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--replace", action="append", default=[], metavar="OLD=NEW",
                        help="literal replacement, applied in the order given")
    parser.add_argument("--in-dir", required=True)
    parser.add_argument("--out-dir", required=True)
    parser.add_argument("files", nargs="+")
    return parser.parse_args(argv)


def normalize_text(text, pairs):
    for old, new in pairs:
        text = text.replace(old, new)
    for pattern, replacement in REGEX_RULES:
        text = pattern.sub(replacement, text)
    return text


def main(argv=None):
    args = parse_args(argv)
    pairs = []
    for item in args.replace:
        old, sep, new = item.partition("=")
        if not sep or not old:
            sys.stderr.write(f"normalize: bad --replace {item!r}\n")
            return 2
        pairs.append((old, new))
    os.makedirs(args.out_dir, exist_ok=True)
    for name in args.files:
        with open(os.path.join(args.in_dir, name), "r", encoding="utf-8", newline="") as handle:
            text = handle.read()
        with open(os.path.join(args.out_dir, name), "w", encoding="utf-8", newline="") as handle:
            handle.write(normalize_text(text, pairs))
    return 0


if __name__ == "__main__":
    sys.exit(main())
