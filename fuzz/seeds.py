"""Writes the seed corpora of the fuzz targets to fuzz/corpus/<target>.

Seeds: every input of the conformance corpus (examples, clause cases,
extension cases) and the .crv files under tests/. The targets that read a
selector byte first (render, ext, safety, export, import) get the input behind fixed
selectors; decode gets the trees of spec-trees/, bbcode the BBCode import cases and
prosemirror the documents of the ProseMirror fixtures. Usage: python3 fuzz/seeds.py <repo root> [--smoke] [extra Markdown file...]
"""

import hashlib
import json
import os
import sys
from pathlib import Path

root = Path(sys.argv[1])
out = root / "fuzz" / "corpus"
deferred_fmt = (root / "fuzz/fixtures/timeout-d1cfc854").read_bytes()


def put(target, data):
    if isinstance(data, str):
        data = data.encode("utf-8")
    if len(data) > 60000:
        return
    d = out / target
    d.mkdir(parents=True, exist_ok=True)
    (d / hashlib.sha1(data).hexdigest()).write_bytes(data)


def load(name):
    return json.loads((root / "spec-conformance" / name).read_text(encoding="utf-8"))


def clause_cases():
    """The cases of `clause-cases/`, one file per lead clause, or of the single file of an older pin."""
    split = sorted((root / "spec-conformance" / "clause-cases").glob("*.json"))
    names = [f"clause-cases/{path.name}" for path in split] or ["clause-cases.json"]
    return [case for name in names for case in load(name)["cases"]]


# Clause cases held in the test suites because carve-rs has not implemented
# their ruling yet, as id: ticket.
HELD = {}

carve, html = [], []
for e in load("examples.json")["examples"] + clause_cases():
    if e.get("id") in HELD:
        continue
    if isinstance(e.get("input"), str):
        carve.append(e["input"])
    if isinstance(e.get("html"), str):
        html.append(e["html"])
    for f in (e.get("files") or {}).values():
        if isinstance(f, dict) and isinstance(f.get("text"), str):
            carve.append(f["text"])


def walk(v):
    if isinstance(v, dict):
        for k, x in v.items():
            if k in ("input", "source") and isinstance(x, str):
                carve.append(x)
            else:
                walk(x)
    elif isinstance(v, list):
        for x in v:
            walk(x)


walk(load("extensions.json"))
for p in sorted(root.glob("tests/**/*.crv")):
    carve.append(p.read_text(encoding="utf-8", errors="replace"))
markdown = [Path(p).read_text(encoding="utf-8") for p in sys.argv[2:] if p != "--smoke"]

carve = list(dict.fromkeys(carve))
for i, s in enumerate(carve):
    for t in ("parse", "fmt", "lint"):
        put(t, s)
    for sel in (0x00, (0x21, 0x46, 0x93, 0x5C)[i % 4]):
        put("render", bytes([sel]) + s.encode())
        put("ext", bytes([sel]) + s.encode())
        put("safety", bytes([sel]) + s.encode())
        put("export", bytes([sel]) + s.encode())
    put("import", bytes([0x01 + i % 3]) + s.encode())
# The carve-rs#4538 reproducer: its fmt call must stay inside the smoke budget.
put("fmt", deferred_fmt)
# carve#7465: a terminal hard break in a continued header cell must be a fixed point.
put("fmt", (root / "fuzz/fixtures/header-hard-break-7465").read_bytes())
# carve-rs#5816: bracket runs past the inline depth cap, split across lines, before links and images (GFM import).
put("import", (root / "fuzz/fixtures/import-capped-5816").read_bytes())
for s in html:
    put("import", b"\x00" + s.encode())
for s in markdown:
    put("import", b"\x01" + s.encode())
    put("import", b"\x02" + s.encode())
bbcode = 0
for f in sorted((root / "spec-conformance/import/bbcode").glob("*.json")):
    for c in json.loads(f.read_text(encoding="utf-8")).get("cases", []):
        if isinstance(c.get("input"), str):
            put("bbcode", c["input"])
            bbcode += 1
pm = 0
kit = json.loads((root / "tests/fixtures/prosemirror/kit-wire.json").read_text(encoding="utf-8"))
bridge = json.loads((root / "tests/fixtures/prosemirror/carve-php-bridge.json").read_text(encoding="utf-8"))
# The kit's mapped cases need their mapping, which the target does not load.
for row in kit["loaded"] + kit["edited"] + bridge["rows"]:
    if isinstance(row.get("pm"), dict):
        put("prosemirror", json.dumps(row["pm"], ensure_ascii=False, separators=(",", ":")))
        pm += 1
trees = 0
for f in sorted((root / "spec-trees").glob("*.json")):
    for t in json.loads(f.read_text(encoding="utf-8")).get("trees", []):
        if isinstance(t.get("tree"), dict):
            put("decode", json.dumps(t["tree"], ensure_ascii=False, separators=(",", ":")))
            trees += 1
print(
    f"{trees} trees, {len(carve)} Carve, {len(html)} HTML, {len(markdown)} Markdown, "
    f"{bbcode} BBCode, {pm} ProseMirror seeds"
)
