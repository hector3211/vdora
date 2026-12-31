"""Limit standalone commentary to 3 lines (31 before pruning), excluding safety notes."""

from pathlib import Path
import re
import sys


def comments(path):
    in_block = False
    for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        text = line.lstrip()
        if path.suffix == ".py":
            if text.startswith("#") and not text.startswith("#!"):
                yield number, text
        elif in_block or text.startswith("/*"):
            in_block = "*/" not in text
            yield number, text
        elif text.startswith("//") and not re.match(r"// SAFETY: \S", text):
            yield number, text


if __name__ == "__main__":
    paths = [*Path("src").rglob("*.rs"), *Path("scripts").rglob("*.py")]
    if not paths:
        sys.exit("Run from the repository root")
    lines = [f"{path}:{n}: {text}" for path in sorted(paths) for n, text in comments(path)]
    if len(lines) > 3:
        print(*lines, sep="\n")
        sys.exit(f"{len(lines)} comment lines (limit 3). Prefer names and tests to narration.")
