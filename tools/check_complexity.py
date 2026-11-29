#!/usr/bin/env python3
"""Reject hand-written Rust functions of the 0.2 engine above cyclomatic complexity 15."""

import re
import sys
from pathlib import Path

import lizard

LIMIT = 15
# Third-party code kept in its upstream shape (jotdown 0.10.0, see src/jotdown/mod.rs).
VENDORED = [Path("src/jotdown")]
SUPPRESSION = re.compile(
    r"^[ \t]*#\s*!?\s*\[[^]]*\b(?:allow|expect)\s*\([^)]*\bclippy\s*::\s*cognitive_complexity\b[^)]*\)",
    re.DOTALL | re.MULTILINE,
)


def main() -> int:
    roots = [Path(arg) for arg in sys.argv[1:]] or [
        Path(root)
        for root in ("src", "build.rs", "cli", "bench/src", "fuzz/src", "fuzz/fuzz_targets")
    ]
    files = sorted(
        path
        for root in roots
        if root.exists()
        for path in (root.rglob("*.rs") if root.is_dir() else [root])
        if not any(path.resolve().is_relative_to(vendored.resolve()) for vendored in VENDORED)
    )
    violations = [
        (function.cyclomatic_complexity, path, function.start_line, function.name)
        for path in files
        for function in lizard.analyze_file(str(path)).function_list
        if function.cyclomatic_complexity > LIMIT
    ]
    suppressions = sorted(
        (path, content.count("\n", 0, match.start()) + 1)
        for path in files
        for content in [path.read_text(encoding="utf-8")]
        for match in SUPPRESSION.finditer(content)
    )
    for score, path, line, name in sorted(violations, reverse=True):
        print(f"{path}:{line}: {name}: cyclomatic complexity {score} (maximum {LIMIT})")
    for path, line in suppressions:
        print(f"{path}:{line}: cognitive_complexity suppression")
    print(f"Scanned {len(files)} Rust files; {len(violations)} functions above {LIMIT}.")
    return bool(violations or suppressions)


if __name__ == "__main__":
    raise SystemExit(main())
