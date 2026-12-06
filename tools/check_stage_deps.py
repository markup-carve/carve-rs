"""Reject reverse dependencies from inline parsing into block parsing."""

from pathlib import Path
import re


ROOT = Path(__file__).resolve().parents[1] / "src" / "inline"
BACKWARD_EDGE = re.compile(r"\bblock\s*::|\buse\s+crate\s*::\s*block\s*;")
GROUPED_IMPORT = re.compile(r"\buse\s+crate\s*::\s*\{[^;]*\bblock\b[^;]*;", re.S)


def main() -> int:
    failures = []
    for path in sorted(ROOT.rglob("*.rs")):
        source = path.read_text()
        for number, line in enumerate(source.splitlines(), 1):
            if BACKWARD_EDGE.search(line):
                failures.append(f"{path.relative_to(ROOT.parent.parent)}:{number}: {line.strip()}")
        for match in GROUPED_IMPORT.finditer(source):
            number = source.count("\n", 0, match.start()) + 1
            failures.append(f"{path.relative_to(ROOT.parent.parent)}:{number}: grouped block import")
    if failures:
        print("inline parsing depends on block parsing:\n" + "\n".join(failures))
        return 1
    print("stage dependencies: inline does not depend on block")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
