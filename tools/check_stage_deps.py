"""Reject reverse dependencies between parsing and output stages."""

from pathlib import Path
import re


SOURCE = Path(__file__).resolve().parents[1] / "src"
ROOT = SOURCE / "inline"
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
    for path in [*sorted((SOURCE / "write").rglob("*.rs")), SOURCE / "view.rs"]:
        source = path.read_text()
        if path.name == "mod.rs" and path.parent.name == "write":
            source = source.split("#[cfg(test)]\nmod authored_fallback_test", 1)[0]
        for number, line in enumerate(source.splitlines(), 1):
            if re.search(r"\bimport\s*::|\buse\s+crate\s*::\s*import\s*;", line):
                failures.append(f"{path.relative_to(SOURCE.parent)}:{number}: importer dependency")
        grouped = re.compile(r"\buse\s+crate\s*::\s*\{[^;]*\bimport\b[^;]*;", re.S)
        for match in grouped.finditer(source):
            number = source.count("\n", 0, match.start()) + 1
            failures.append(f"{path.relative_to(SOURCE.parent)}:{number}: grouped importer import")
    for path in sorted((SOURCE / "html").rglob("*.rs")):
        source = path.read_text()
        for number, line in enumerate(source.splitlines(), 1):
            if re.search(r"\bwrite\s*::", line):
                failures.append(f"{path.relative_to(SOURCE.parent)}:{number}: writer dependency")
        imports = re.compile(
            r"\buse\s+crate\s*::\s*write\b(?:\s+as\s+\w+)?\s*;"
            r"|\buse\s+crate\s*::\s*\{[^;]*\bwrite\b[^;]*;",
            re.S,
        )
        for match in imports.finditer(source):
            number = source.count("\n", 0, match.start()) + 1
            failures.append(f"{path.relative_to(SOURCE.parent)}:{number}: writer import")
    if failures:
        print("backward stage dependencies:\n" + "\n".join(failures))
        return 1
    print("stage dependencies: inline, writer, and renderer have no backward edges")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
