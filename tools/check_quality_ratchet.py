#!/usr/bin/env python3
"""Keep the typed-boundary and panic/whole-tree-clone counts monotone."""

import json
from pathlib import Path
import re

ROOT = Path(__file__).resolve().parents[1]
BASELINE = ROOT / "tools/quality-ratchet.json"
INITIAL_CEILINGS = {
    "non_boundary_serde_value_uses": 2943,
    "expect_calls": 56,
    "whole_tree_clones": 12,
}
PATTERNS = {
    "expect_calls": re.compile(r"\.expect\s*\("),
    "whole_tree_clones": re.compile(r"\b(?:tree|document|doc)\.clone\s*\("),
}
SERDE_VALUE_BOUNDARY = (
    "src/api/json.rs",  # binding boundary
    "src/ast/owned/wire.rs",  # the engine's own tree JSON boundary
)
FULL_PATH = re.compile(r"\bserde_json::(?:value::)?Value\b")
USE = re.compile(r"^\s*(?:pub(?:\([^)]*\))?\s+)?use\s+([^;]*);", re.MULTILINE)
CFG_TEST_MOD = re.compile(r"^\s*#\[cfg\(test\)\]\s*\n\s*mod\s+\w+\s*\{", re.MULTILINE)


def without_test_modules(source: str) -> str:
    """Drops every `#[cfg(test)] mod name { ... }`: the ratchet counts library code."""
    while (m := CFG_TEST_MOD.search(source)) is not None:
        depth, at = 0, m.end() - 1
        for at in range(m.end() - 1, len(source)):
            depth += {"{": 1, "}": -1}.get(source[at], 0)
            if depth == 0:
                break
        source = source[: m.start()] + source[at + 1 :]
    return source


def without_comments(source: str) -> str:
    return "\n".join(line.split("//", 1)[0] for line in source.splitlines())


def imported_names(use_tree: str, prefix: str) -> list[str]:
    """Local names a `use` tree binds to `<prefix>::Value` (`Value`, `Value as X`)."""
    use_tree = re.sub(r"\s+", " ", use_tree)
    head = re.escape(prefix)
    names = re.findall(rf"^{head}::(?:value::)?Value(?: as (\w+))?$", use_tree)
    if names:
        return [names[0] or "Value"]
    braced = re.match(rf"^{head}::(?:value::)?\{{(.*)\}}$", use_tree)
    if not braced:
        return []
    return [
        m.group(1) or "Value"
        for item in braced.group(1).split(",")
        if (m := re.fullmatch(r"\s*Value(?: as (\w+))?\s*", item))
    ]


def parent_module(rel: str) -> str | None:
    path = Path(rel)
    if path.name == "mod.rs":
        path = path.parent
    parent = path.parent
    if parent.as_posix() == "src":
        return "src/lib.rs"
    for candidate in (parent.with_suffix(".rs"), parent / "mod.rs"):
        if (ROOT / candidate).is_file():
            return candidate.as_posix()
    return None


def serde_value_names(rel: str, sources: dict[str, str], seen: frozenset = frozenset()) -> set[str]:
    """Names that stand for `serde_json::Value` in a file, through `use super::`."""
    source = sources.get(rel)
    if source is None or rel in seen:
        return set()
    names: set[str] = set()
    for m in USE.finditer(source):
        tree = m.group(1).strip()
        names.update(imported_names(tree, "serde_json"))
        super_names = imported_names(tree, "super")
        if super_names:
            nested = m.group(0).startswith((" ", "\t"))
            parent = rel if nested else parent_module(rel)
            if parent is not None and "Value" in serde_value_names(parent, sources, seen | {rel}):
                names.update(super_names)
    return names


def serde_value_uses(rel: str, sources: dict[str, str]) -> int:
    """Each spelling of `serde_json::Value` outside `use` lines: full paths, and
    the bare names a file binds to it (`Value`, `Value::Object`, an alias)."""
    code = without_comments(USE.sub("", without_test_modules(sources[rel])))
    uses = len(FULL_PATH.findall(code))
    for name in serde_value_names(rel, sources):
        uses += len(re.findall(rf"(?<![\w:]){re.escape(name)}\b", code))
    return uses


def count() -> dict[str, int]:
    totals = dict.fromkeys(INITIAL_CEILINGS, 0)
    sources = {
        path.relative_to(ROOT).as_posix(): path.read_text()
        for path in (ROOT / "src").rglob("*.rs")
        if not path.relative_to(ROOT).as_posix().startswith("src/jotdown/")  # vendored parser
    }
    for rel, source in sources.items():
        for name, pattern in PATTERNS.items():
            totals[name] += len(pattern.findall(source))
        if rel not in SERDE_VALUE_BOUNDARY:
            totals["non_boundary_serde_value_uses"] += serde_value_uses(rel, sources)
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
