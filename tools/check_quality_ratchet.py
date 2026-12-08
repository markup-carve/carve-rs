#!/usr/bin/env python3
"""Keep the typed-boundary and panic/whole-tree-clone counts monotone."""

import json
from pathlib import Path
import re

ROOT = Path(__file__).resolve().parents[1]
BASELINE = ROOT / "tools/quality-ratchet.json"
INITIAL_CEILINGS = {
    "non_boundary_serde_value": 161,
    "expect_calls": 56,
    "whole_tree_clones": 12,
}
PATTERNS = {
    "non_boundary_serde_value": re.compile(r"\bserde_json::Value\b"),
    "expect_calls": re.compile(r"\.expect\s*\("),
    "whole_tree_clones": re.compile(r"\b(?:tree|document|doc)\.clone\s*\("),
}


def count() -> dict[str, int]:
    totals = dict.fromkeys(PATTERNS, 0)
    for path in (ROOT / "src").rglob("*.rs"):
        rel = path.relative_to(ROOT).as_posix()
        if rel.startswith("src/jotdown/"):
            continue  # vendored parser
        source = path.read_text()
        for name, pattern in PATTERNS.items():
            if name == "non_boundary_serde_value" and rel in (
                "src/api/json.rs",  # binding boundary
                "src/ast/owned/wire.rs",  # the engine's own tree JSON boundary
            ):
                continue
            totals[name] += len(pattern.findall(source))
    return totals


def main() -> None:
    actual = count()
    baseline = json.loads(BASELINE.read_text())
    for name, value in actual.items():
        ceiling = INITIAL_CEILINGS[name]
        if baseline[name] > ceiling:
            raise SystemExit(f"{name}: baseline {baseline[name]} exceeds original {ceiling}")
        if value > baseline[name]:
            raise SystemExit(f"{name}: {value} exceeds baseline {baseline[name]}")
        if value < baseline[name]:
            raise SystemExit(f"{name}: lower baseline from {baseline[name]} to {value}")
        print(f"{name}: {value} / {baseline[name]}")


if __name__ == "__main__":
    main()
