#!/usr/bin/env python3
"""Keep the typed-boundary and panic/whole-tree-clone counts monotone."""

import json
from pathlib import Path
import re

ROOT = Path(__file__).resolve().parents[1]
BASELINE = ROOT / "tools/quality-ratchet.json"
INITIAL_CEILINGS = {
    "non_boundary_serde_value_uses": 3001,
    "expect_calls": 56,
    "whole_tree_clones": 12,
}
PATTERNS = {
    "expect_calls": re.compile(r"\.expect\s*\("),
    "whole_tree_clones": re.compile(r"\b(?:tree|document|doc)\.clone\s*\("),
}
SERDE_VALUE_BOUNDARY = (
    "src/api/json.rs",  # binding boundary
    "src/api/json/standard_calls.rs",  # extracted binding calls
    "src/api/json/table.rs",  # extracted binding calls
    "src/api/json_text.rs",  # tree JSON text to a value and back
    "src/api/json_payload.rs",  # opaque JSON payload boundary
    "src/api/annotation_ranges.rs",  # annotation sidecar wire boundary
    "src/api/patch/typed.rs",  # RFC 6902 wire boundary
    "src/ast/owned/wire.rs",  # the engine's own tree JSON boundary
)
FULL_PATH = re.compile(r"\bserde_json::(?:value::)?Value\b")
USE = re.compile(r"^[ \t]*(?:pub(?:\([^)]*\))?\s+)?use\s+([^;]*);", re.MULTILINE)
CFG_TEST_MOD = re.compile(
    r"^[ \t]*#\[cfg\(test\)\]\s*((?:#\[[^\]]*\]\s*)*)(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)\s*([{;])",
    re.MULTILINE,
)
PATH_ATTR = re.compile(r'#\[path\s*=\s*"([^"]+)"\]')


def without_test_modules(source: str) -> str:
    """Drops every inline `#[cfg(test)] mod name { ... }`: the ratchet counts library code."""
    at = 0
    while (m := CFG_TEST_MOD.search(source, at)) is not None:
        if m.group(3) == ";":
            at = m.end()
            continue
        depth, end = 0, m.end() - 1
        for end in range(m.end() - 1, len(source)):
            depth += {"{": 1, "}": -1}.get(source[end], 0)
            if depth == 0:
                break
        source = source[: m.start()] + source[end + 1 :]
    return source


def test_module_files(sources: dict[str, str]) -> set[str]:
    """Files declared by `#[cfg(test)] mod name;`, and the files those declare."""
    found: set[str] = set()
    pending = list(sources)
    while pending:
        rel = pending.pop()
        path = Path(rel)
        own_dir = path.parent if path.name in ("mod.rs", "lib.rs") else path.with_suffix("")
        for m in CFG_TEST_MOD.finditer(sources[rel]):
            if m.group(3) != ";":
                continue
            attr = PATH_ATTR.search(m.group(1))
            name = m.group(2)
            candidates = (
                [path.parent / attr.group(1)] if attr else [own_dir / f"{name}.rs", own_dir / name / "mod.rs"]
            )
            for candidate in candidates:
                child = Path(*candidate.parts).as_posix()
                if child in sources and child not in found:
                    found.add(child)
                    pending.append(child)
    return found | {
        rel
        for rel in sources
        for parent in found
        if rel != parent and rel.startswith(Path(parent).with_suffix("").as_posix() + "/")
    }


def without_comments(source: str) -> str:
    return "\n".join(line.split("//", 1)[0] for line in source.splitlines())


def use_items(use_tree: str) -> list[tuple[list[str], str]]:
    """`(path, local name)` of each `Value` a `use` tree imports (`Value`, `Value as X`)."""
    use_tree = re.sub(r"\s*(::|,|\{|\})\s*", r"\1", re.sub(r"\s+", " ", use_tree)).strip()
    if "{" not in use_tree:
        path, _, alias = use_tree.partition(" as ")
        *head, last = path.split("::")
        return [(head, alias or "Value")] if last == "Value" else []
    prefix, inner = use_tree.split("{", 1)
    items, depth, part = [], 0, ""
    for ch in inner[: inner.rindex("}")] + ",":
        depth += {"{": 1, "}": -1}.get(ch, 0)
        if ch == "," and depth == 0:
            items.extend(use_items(prefix + part))
            part = ""
        else:
            part += ch
    return items


def module_path(rel: str) -> list[str]:
    parts = list(Path(rel).with_suffix("").parts[1:])
    if parts and parts[-1] in ("mod", "lib"):
        parts.pop()
    return parts


def module_file(path: list[str]) -> str | None:
    if not path:
        return "src/lib.rs"
    for candidate in (f"src/{'/'.join(path)}.rs", f"src/{'/'.join(path)}/mod.rs"):
        if (ROOT / candidate).is_file():
            return candidate
    return None


def binds_serde_value(path: list[str], rel: str, nested: bool, sources, seen) -> bool:
    """True when the module at `path`, read from `rel`, binds `Value` to serde's."""
    if path and path[0] == "serde_json":
        return path in (["serde_json"], ["serde_json", "value"])
    target = module_path(rel)
    if path and path[0] == "crate":
        target, path = [], path[1:]
    elif path and path[0] == "self":
        path = path[1:]
    elif path and path[0] == "super":
        # In an inline module the first `super` is the file's own module.
        if not nested:
            target = target[:-1]
        path = path[1:]
        while path and path[0] == "super":
            target, path = target[:-1], path[1:]
    else:
        return False
    target_file = module_file(target + path)
    return target_file is not None and "Value" in serde_value_names(target_file, sources, seen | {rel})


def serde_value_names(rel: str, sources: dict[str, str], seen: frozenset = frozenset()) -> set[str]:
    """Names that stand for `serde_json::Value` in a file, through `use` paths."""
    source = sources.get(rel)
    if source is None or rel in seen:
        return set()
    names: set[str] = set()
    for m in USE.finditer(source):
        nested = m.group(0).startswith((" ", "\t"))
        for path, name in use_items(m.group(1)):
            if binds_serde_value(path, rel, nested, sources, seen):
                names.add(name)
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
    test_files = test_module_files(sources)
    for rel, source in sources.items():
        for name, pattern in PATTERNS.items():
            totals[name] += len(pattern.findall(source))
        if rel not in SERDE_VALUE_BOUNDARY and rel not in test_files:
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
