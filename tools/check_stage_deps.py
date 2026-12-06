"""Reject reverse dependencies from inline parsing into block parsing."""

from pathlib import Path
import re


ROOT = Path(__file__).resolve().parents[1] / "src" / "inline"
BACKWARD_EDGE = re.compile(r"\bcrate\s*::\s*block\s*::")


def main() -> int:
    failures = []
    for path in sorted(ROOT.rglob("*.rs")):
        for number, line in enumerate(path.read_text().splitlines(), 1):
            if BACKWARD_EDGE.search(line):
                failures.append(f"{path.relative_to(ROOT.parent.parent)}:{number}: {line.strip()}")
    if failures:
        print("inline parsing depends on block parsing:\n" + "\n".join(failures))
        return 1
    print("stage dependencies: inline does not depend on block")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
