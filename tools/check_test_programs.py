"""Keep the integration tests in the groups under tests/: each file directly in tests/ links a program of its own."""

from pathlib import Path
import re


TESTS = Path(__file__).resolve().parents[1] / "tests"
# The files that need a program of their own; each says why in its header.
ALLOWED = {
    "extension_slots_6211.rs",
    "the_library_opens_no_file_without_the_fs_feature.rs",
}
# The 0.1 ledger of markup-carve/carve still names these files here; tests/compat01/ links to them until it names the group.
PENDING = "compat01"
# The path of a redirected module and the name of a module.
MODULE = re.compile(r'^(?:#\[path = "([^"]+)"\]\n)?mod (\w+);', re.M)
GROUPS = {
    "api": "the public API, typed trees, JSON requests and streaming",
    "cli": "the command line",
    "conformance": "the conformance corpus of the specification",
    "core": "rules that span several stages",
    "export": "Markdown, plain-text and ANSI exports",
    "extension": "standard and host extensions",
    "format": "fmt",
    "import": "imports in general and BBCode",
    "import_djot": "Djot import",
    "import_html": "HTML import",
    "import_markdown": "Markdown and GFM import",
    "import_prosemirror": "ProseMirror trees",
    "include": "include expansion",
    "inline": "inline parsing",
    "layout": "block parsing",
    "linearity": "time linear in the input",
    "lint": "lint rules",
    "parser": "parser calls",
    "patch": "diffs, patches and merges",
    "render": "HTML output, profiles and URL policies",
    "snippet": "snippets",
    "writer": "the Carve writer",
}


def main() -> int:
    failures = [
        f"tests/{path.name}: move it into a group, tests/<group>/{path.name}, and add `mod {path.stem};` to its main.rs"
        for path in sorted(TESTS.glob("*.rs"))
        if path.name not in ALLOWED and not path.name.startswith(PENDING)
    ]
    groups = sorted({path.parent for path in TESTS.glob("*/*.rs")} - {TESTS / "support", TESTS / PENDING})
    for group in groups:
        name = f"tests/{group.name}"
        main_file = group / "main.rs"
        if group.name not in GROUPS:
            failures.append(f"{name}/: a new test program; use a group, or add this one to GROUPS here")
        if not main_file.exists():
            failures.append(f"{name}/: never compiled, it has no main.rs")
            continue
        modules = {
            path or f"{module}.rs"
            for path, module in MODULE.findall(main_file.read_text(encoding="utf-8"))
        }
        failures += [
            f"{name}/{path.name}: never compiled, add `mod {path.stem};` to {name}/main.rs"
            for path in sorted(group.glob("*.rs"))
            if path.name not in modules | {"main.rs"}
        ]
    failures += [
        f"tests/{name}/: listed in GROUPS here, but it holds no test"
        for name in sorted(GROUPS.keys() - {group.name for group in groups})
    ]
    if failures:
        print("test programs:\n" + "\n".join(failures))
        print("groups:\n" + "\n".join(f"  {name}: {about}" for name, about in GROUPS.items()))
        return 1
    print(f"test programs: {len(groups)} groups and {len(ALLOWED)} single files")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
