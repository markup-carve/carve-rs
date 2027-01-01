// Runs the wasm32-wasip1 build of carve the way carve-go and hugo-carve do:
// `carve call` with one JSON request on standard input.
// Usage: node tools/wasi-smoke.mjs path/to/carve.wasm
import { readFile, writeFile, mkdtemp, rm } from "node:fs/promises";
import { openSync, closeSync, readFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { WASI } from "node:wasi";
import { setFlagsFromString } from "node:v8";
import { runInNewContext } from "node:vm";

// Node 22 segfaults once a dozen finished instances wait for collection.
setFlagsFromString("--expose-gc");
const gc = runInNewContext("gc");

const wasm = await WebAssembly.compile(await readFile(process.argv[2]));

async function call(request, preopens = {}) {
  const dir = await mkdtemp(join(tmpdir(), "carve-wasi-"));
  const open = [];
  try {
    await writeFile(join(dir, "in.json"), JSON.stringify(request));
    const stdin = openSync(join(dir, "in.json"), "r");
    open.push(stdin);
    const stdout = openSync(join(dir, "out.json"), "w");
    open.push(stdout);
    const wasi = new WASI({ version: "preview1", args: ["carve", "call"], stdin, stdout, preopens, returnOnExit: true });
    // Node 22 crashes when a garbage collection starts in its fast path for WASI calls; a JavaScript function avoids that path.
    const calls = Object.entries(wasi.getImportObject().wasi_snapshot_preview1).map(([name, run]) => [name, (...args) => run(...args)]);
    const instance = await WebAssembly.instantiate(wasm, { wasi_snapshot_preview1: Object.fromEntries(calls) });
    const status = wasi.start(instance);
    gc();
    return { status, response: JSON.parse(readFileSync(join(dir, "out.json"), "utf8")) };
  } finally {
    open.forEach(closeSync);
    // The answers of the deep chains are about 20 MB each.
    await rm(dir, { recursive: true });
  }
}

const checks = [
  [{ call: "render", source: "Hi *there*" }, 0, (r) => r.ok.html === "<p>Hi <strong>there</strong></p>"],
  [{ call: "parse", source: "x", positions: false }, 0, (r) => r.ok.tree.type === "document"],
  [{ call: "lint", source: "# A\n\n# A\n" }, 0, (r) => Array.isArray(r.ok.diagnostics)],
  [{ call: "render", source: "x", options: { nope: 1 } }, 2, (r) => r.error.category === "usage"],
  // carve-rs#4327, #4328, #4329: the writer, the HTML importer and the standard extensions.
  [{ call: "format", source: "Hi _there_\n" }, 0, (r) => r.ok.source === "Hi \\_there_\n"],
  [
    { call: "write", tree: { type: "document", astVersion: "3.0", children: [{ type: "thematic_break" }] } },
    0,
    (r) => r.ok.output === "***\n",
  ],
  [
    { call: "importDocument", source: "<p>Hi <strong>there</strong></p>", from: "html" },
    0,
    (r) => r.ok.source === "Hi *there*\n" && r.ok.tree.type === "document",
  ],
  [
    { call: "render", source: ':::: tabs\n::: tab "A"\nx\n:::\n::::\n', options: { extensions: ["carve.tabs"], renderers: { "carve.tabs": "standard" } } },
    0,
    (r) => r.ok.html.startsWith('<div class="tabs"'),
  ],
];
let failed = 0;
for (const [request, status, ok] of checks) {
  const got = await call(request);
  if (got.status !== status || !ok(got.response)) {
    failed++;
    console.error("FAIL", JSON.stringify(request), got.status, JSON.stringify(got.response));
  }
}
const tree = (await call({ call: "parse", source: "# T" })).response.ok.tree;
const round = await call({ call: "decodeTree", json: JSON.stringify(tree) });
if (round.status !== 0 || round.response.ok.tree.type !== "document") {
  failed++;
  console.error("FAIL decodeTree", JSON.stringify(round.response));
}
// The nesting bound of tree JSON on this target: a file at the nesting limits reads, a deeper text is refused.
const bound = 1350; // JSON_DEPTH in src/reader.rs
const wrap = (n, type, inner) => `{"type":"${type}","children":[`.repeat(n) + inner + "]}".repeat(n);
const document = (inner) => `{"type":"document","astVersion":"3.0","children":[${inner}]}`;
const full = wrap(200, "block_quote", wrap(1, "paragraph", wrap(200, "emphasis", '{"type":"text","value":"x"}')));
const tooDeep = (r) => r.error?.name === "CarveTreeError" && r.error.reason === "too-deep";
const arrays = (n) => "[".repeat(n) + "]".repeat(n);
const objects = (n) => '{"a":'.repeat(n) + "1" + "}".repeat(n);
for (const [name, json, ok] of [
  ["full tree", document(full), (r) => r.ok?.tree.type === "document"],
  ["sections at the bound", document(wrap(Math.floor((bound - 7) / 2), "section", wrap(1, "paragraph", '{"type":"text","value":"x"}'))), (r) => r.ok?.tree.type === "document"],
  ["arrays at the bound", arrays(bound), (r) => r.error?.name === "CarveTreeError" && !tooDeep(r)],
  ["objects at the bound", objects(bound), (r) => r.error?.name === "CarveTreeError" && !tooDeep(r)],
  ["arrays above the bound", arrays(bound + 1), tooDeep],
  ...[10_000, 100_000].flatMap((n) => [
    [`${n} closed arrays`, arrays(n), tooDeep],
    [`${n} open arrays`, "[".repeat(n), tooDeep],
    [`${n} closed objects`, objects(n), tooDeep],
  ]),
]) {
  const got = await call({ call: "decodeTree", json });
  if (!ok(got.response)) {
    failed++;
    console.error("FAIL decodeTree", name, got.status, JSON.stringify(got.response).slice(0, 300));
  }
}
const migrated = await call({ call: "migrateTree", tree: JSON.parse(arrays(bound + 1)) });
if (!tooDeep(migrated.response)) {
  failed++;
  console.error("FAIL migrateTree above the bound", JSON.stringify(migrated.response).slice(0, 300));
}
// The tree of a document transform has the same bound: its inserted node stands two levels higher than in the request.
for (const [n, refused] of [[bound - 4, false], [bound - 3, true]]) {
  const insert = { type: "paragraph", children: [], data: { "ex.a": JSON.parse(arrays(n)) } };
  const documentTransforms = [{ name: "ex.a", after: "/children/0", insert }];
  const got = await call({ call: "renderWithDiagnostics", source: "x", host: { documentTransforms } });
  const text = JSON.stringify(got.response);
  if (!text.includes("<p>x</p>") || text.includes("JSON nesting exceeds the reader bound") !== refused) {
    failed++;
    console.error("FAIL transform", n, text.slice(0, 300));
  }
}
// The deepest tree known from one file: a table cell at both nesting limits.
const quotes = "> ".repeat(200);
const cell = `${"[".repeat(200)}\`c\`{.x k="v"}${"]{.x}".repeat(200)}`;
const parsed = await call({ call: "parse", source: `${quotes}|= h |\n${quotes}| ${cell} |\n` });
const reread = await call({ call: "decodeTree", json: JSON.stringify(parsed.response.ok?.tree ?? null) });
if (reread.response.ok?.tree.type !== "document") {
  failed++;
  console.error("FAIL decodeTree of a full table cell", JSON.stringify(reread.response).slice(0, 300));
}
const formatted = await call({ call: "format", source: `${quotes}|= h |\n${quotes}| ${cell} |\n` });
if (!formatted.response.ok?.source.includes(cell.replace('"v"', "v"))) {
  failed++;
  console.error("FAIL format of a full table cell", JSON.stringify(formatted.response).slice(0, 300));
}
const rendered = await call({ call: "render", tree: JSON.parse(document(full)) });
if (!rendered.response.ok?.html.includes("<em>x</em>")) {
  failed++;
  console.error("FAIL render of the full tree", JSON.stringify(rendered.response).slice(0, 300));
}
// carve-rs#4326: a contained resolver reads a target inside its mounted root.
const root = await mkdtemp(join(tmpdir(), "carve-root-"));
await writeFile(join(root, "part.crv"), "*inside*\n");
const included = await call(
  { call: "renderWithDiagnostics", source: "{{ part.crv }}", options: { includes: { root: "/carve-root", file: "main.crv" } } },
  { "/carve-root": root },
);
if (included.status !== 0 || included.response.ok?.html !== "<p><strong>inside</strong></p>") {
  failed++;
  console.error("FAIL include", JSON.stringify(included.response));
}
// The nesting limits start again in each included file, so the tree of a chain is deeper than that of one file.
for (const [files, depth] of [[3, 170], [4, 130], [17, 30], [3, 199]]) {
  const quoted = "> ".repeat(depth);
  const source = (i) => `${quoted}${i + 1 < files ? `{{ chain-${i + 1}.crv }}` : "a"}\n`;
  for (let i = 1; i < files; i++) await writeFile(join(root, `chain-${i}.crv`), source(i));
  const options = { includes: { root: "/carve-root", file: "main.crv" } };
  const { tree } = (await call({ call: "parse", source: source(0), options }, { "/carve-root": root })).response.ok ?? {};
  const read = await call({ call: "decodeTree", json: JSON.stringify(tree ?? null) });
  const html = (await call({ call: "render", tree: read.response.ok?.tree ?? null })).response.ok?.html ?? "";
  if (html.split("<blockquote>").length - 1 !== files * depth) {
    failed++;
    console.error("FAIL chain", files, depth, JSON.stringify(read.response).slice(0, 300));
  }
}
// The longest chain (C2-A-171), each file at the block nesting limit and the last one at the inline limit too, fits
// the stack of this build in every call that expands includes (carve-rs#6412).
{
  const [files, depth] = [17, 199];
  const quoted = "> ".repeat(depth);
  const source = (i) =>
    i + 1 < files
      ? `${quoted}= H\n${quoted}\n${quoted}{{ long-${i + 1}.crv @shift:1 }}\n`
      : `${quoted}${"[".repeat(depth)}a${"]{.x}".repeat(depth)}\n`;
  for (let i = 1; i < files; i++) await writeFile(join(root, `long-${i}.crv`), source(i));
  const options = { includes: { root: "/carve-root", file: "main.crv" } };
  // The tree is too deep for JSON.stringify here.
  const quotes = (tree) => {
    let found = 0;
    for (const open = [tree]; open.length; ) {
      const node = open.pop();
      if (node.type === "block_quote") found++;
      open.push(...(node.children ?? []));
    }
    return found === files * depth;
  };
  // Every block of the chain and the text in the last file (carve#8983).
  const whole = (r) =>
    r.html.split("<blockquote>").length === files * depth + 1 &&
    r.html.split("</blockquote>").length === files * depth + 1 &&
    r.html.split('<span class="x">').length === depth + 1;
  for (const [name, ok] of [
    ["render", whole],
    ["renderWithDiagnostics", whole],
    ["renderView", (r) => quotes(r.tree)],
    ["parse", (r) => quotes(r.tree)],
    ["parseWithDiagnostics", (r) => quotes(r.tree)],
    ["lint", (r) => Array.isArray(r.diagnostics)],
    ["format", (r) => r.source === source(0).replace(/ +$/gm, "")],
  ]) {
    let got;
    try {
      got = (await call({ call: name, source: source(0), options }, { "/carve-root": root })).response;
    } catch (e) {
      got = { trap: String(e) };
    }
    if (!got.ok || !ok(got.ok)) {
      failed++;
      console.error("FAIL longest chain", name, got.trap ?? JSON.stringify(got.error) ?? "wrong result");
    }
  }
}
// Divs take more of the stack for each level than quotes, and a shift walks the tree again.
{
  const [files, depth] = [17, 199];
  const levels = Array.from({ length: depth }, (_, i) => ":".repeat(depth + 2 - i));
  const source = (i) =>
    [
      ...levels.map((fence) => `${fence} a`),
      i + 1 < files ? `{{ div-${i + 1}.crv }}` : "= End",
      ...levels.toReversed(),
      "",
    ].join("\n");
  for (let i = 1; i < files; i++) await writeFile(join(root, `div-${i}.crv`), source(i));
  const includes = { root: "/carve-root", file: "main.crv" };
  const whole = (tree, level) => {
    let divs = 0;
    let heading;
    for (const open = [tree]; open.length; ) {
      const node = open.pop();
      if (node.type === "div") divs++;
      if (node.type === "heading") heading = node.level;
      open.push(...(node.children ?? []));
    }
    return divs === files * depth && heading === level;
  };
  // The formatter widens a fence past those of the included files.
  const fences = (text) => text.trimEnd().replace(/:+/g, ":");
  const closed = (r) =>
    r.html.split("<div").length === files * depth + 1 &&
    r.html.split("</div>").length === files * depth + 1 &&
    r.html.includes(">End</h");
  for (const [name, options, ok] of [
    ["render", {}, closed],
    ["render", { headingShift: 1 }, closed],
    ["renderView", { headingShift: 1 }, (r) => whole(r.tree, 2)],
    ["parse", {}, (r) => whole(r.tree, 1)],
    ["lint", {}, (r) => Array.isArray(r.diagnostics)],
    ["format", {}, (r) => fences(r.source) === fences(source(0))],
  ]) {
    let got;
    try {
      got = (await call({ call: name, source: source(0), options: { ...options, includes } }, { "/carve-root": root }))
        .response;
    } catch (e) {
      got = { trap: String(e) };
    }
    if (!got.ok || !ok(got.ok)) {
      failed++;
      const why = got.trap ?? JSON.stringify(got.error) ?? "wrong result";
      console.error("FAIL chain of divs", name, JSON.stringify(options), why);
    }
  }
}
// The expansion of snippet uses walks the whole chain once more (carve-rs#6467).
for (const [kind, block] of [
  ["quotes", (inner) => `${"> ".repeat(199)}${inner}\n`],
  ["lists", (inner) => `${"- ".repeat(99)}${inner}\n`],
  [
    "divs",
    (inner) => {
      const levels = Array.from({ length: 199 }, (_, i) => ":".repeat(201 - i));
      return [...levels.map((fence) => `${fence} a`), inner, ...levels.toReversed(), ""].join("\n");
    },
  ],
]) {
  const files = 17;
  const source = (i) => block(i + 1 < files ? `{{ use-${kind}-${i + 1}.crv }}` : "{{ $v }} end");
  for (let i = 1; i < files; i++) await writeFile(join(root, `use-${kind}-${i}.crv`), source(i));
  const options = { includes: { root: "/carve-root", file: "main.crv" } };
  const texts = (tree) => {
    let found = 0;
    for (const open = [tree]; open.length; ) {
      const node = open.pop();
      if (node.type === "text" && node.value === "X ") found++;
      open.push(...(node.children ?? []));
    }
    return found;
  };
  for (const [name, ok] of [
    ["render", (r) => r.html.split("X <strong>b</strong>").length === 3 && r.html.includes("X <strong>b</strong> end")],
    // The definition and both uses.
    ["renderView", (r) => texts(r.tree) === 3],
    ["lint", (r) => !r.diagnostics.some((d) => d.code.startsWith("snippet-"))],
  ]) {
    let got;
    try {
      const request = { call: name, source: `{$v}: X *b*\n\n{{ $v }}\n\n${source(0)}`, options };
      got = (await call(request, { "/carve-root": root })).response;
    } catch (e) {
      got = { trap: String(e) };
    }
    if (!got.ok || !ok(got.ok)) {
      failed++;
      console.error("FAIL chain with a snippet", kind, name, got.trap ?? JSON.stringify(got.error) ?? "wrong result");
    }
  }
}
// A document transform works on the whole chain too (carve-rs#6500).
for (const [kind, block] of [
  ["quotes", (inner) => inner.map((line) => `${"> ".repeat(199)}${line}`.trimEnd())],
  [
    "divs",
    (inner) => {
      const levels = Array.from({ length: 199 }, (_, i) => ":".repeat(201 - i));
      return [...levels.map((fence) => `${fence} a`), ...inner, ...levels.toReversed()];
    },
  ],
]) {
  const files = 17;
  const last = ["{#deep}", "= Deep", "", "A :term[x] and </#deep> :index[w] ^[note]"];
  const source = (i) => `${block(i + 1 < files ? [`{{ call-${kind}-${i + 1}.crv }}`] : last).join("\n")}\n`;
  for (let i = 1; i < files; i++) await writeFile(join(root, `call-${kind}-${i}.crv`), source(i));
  const includes = { root: "/carve-root", file: "main.crv" };
  const opened = kind === "quotes" ? "<blockquote>" : '<div class="a">';
  for (const name of ["cite", "glossary", "tabs", "index", "toc", "references", "headingNumbers", "headingPermalinks", "codeCallouts"]) {
    const extension = `carve.${name}`;
    const options = { includes, extensions: [extension], renderers: { [extension]: "standard" } };
    for (const [target, ok] of [
      ["render", (r) => r.html.split(opened).length === files * 199 + 1 && r.html.includes('href="#deep"') && r.html.includes('id="fn1"')],
      ["renderView", (r) => r.tree.type === "document"],
    ]) {
      let got;
      try {
        got = (await call({ call: target, source: source(0), options }, { "/carve-root": root })).response;
      } catch (e) {
        got = { trap: String(e) };
      }
      if (!got.ok || !ok(got.ok)) {
        failed++;
        console.error("FAIL chain with a transform", kind, name, target, got.trap ?? JSON.stringify(got.error) ?? "wrong result");
      }
    }
  }
}
// An item whose nested list stands behind its paragraph, and a directive that holds the rest of the chain.
for (const [kind, extension, tag, count, source] of [
  [
    "items",
    null,
    "<li>",
    17 * 50,
    (inner) => {
      const levels = Array.from({ length: 50 }, (_, i) => `${"  ".repeat(i)}- p\n`);
      return [...levels, `${"  ".repeat(50)}${inner}`, ""].join("\n");
    },
  ],
  [
    "toc",
    "carve.tocPlacement",
    "<blockquote>",
    16 * 199,
    (inner, i) => (i === 5 ? `::: toc\n${inner}\n:::\n` : `${"> ".repeat(199)}${inner}\n`),
  ],
]) {
  const files = 17;
  const text = (i) => source(i + 1 < files ? `{{ hold-${kind}-${i + 1}.crv }}` : "INNERMOST", i);
  for (let i = 1; i < files; i++) await writeFile(join(root, `hold-${kind}-${i}.crv`), text(i));
  const options = {
    includes: { root: "/carve-root", file: "main.crv" },
    ...(extension && { extensions: [extension], renderers: { [extension]: "standard" } }),
  };
  let got;
  try {
    got = (await call({ call: "render", source: `= Title\n\n${text(0)}`, options }, { "/carve-root": root })).response;
  } catch (e) {
    got = { trap: String(e) };
  }
  const html = got.ok?.html ?? "";
  if (html.split(tag).length !== count + 1 || !html.includes("INNERMOST")) {
    failed++;
    console.error("FAIL chain held by", kind, got.trap ?? JSON.stringify(got.error) ?? "wrong result");
  }
}
// The formatter works on a chain that a block of an extension holds (carve-rs#6516).
// The include in the last file is over the depth limit: its diagnostic shows that the chain was expanded to its end.
for (const [kind, last, holders, block] of [
  ["quotes", "{{ deeper.crv }}\n", ["details", "tabs", "codeGroup", "listTable"], (inner) => `${"> ".repeat(199)}${inner}\n`],
  [
    "divs",
    "::: details\n{{ deeper.crv }}\n:::\n",
    ["details", "listTable"],
    (inner) => {
      const levels = Array.from({ length: 199 }, (_, i) => ":".repeat(201 - i));
      return [...levels.map((fence) => `${fence} a`), inner, ...levels.toReversed(), ""].join("\n");
    },
  ],
]) {
  const files = 17;
  const rich = '{#a k="a b"}\n= H *b*\n\n- a[^n]\n-\n\n|= h |= i |\n| c | < |\n\n[^n]: note\n\n';
  for (let i = 1; i < files; i++) {
    const text = rich + (i + 1 < files ? block(`{{ format-${kind}-${i + 1}.crv }}`) : last);
    await writeFile(join(root, `format-${kind}-${i}.crv`), text);
  }
  const use = `{{ format-${kind}-1.crv }}`;
  const end = `format-${kind}-${files - 1}.crv`;
  const isEnd = ({ code, file }) => code === "include-depth" && file === end;
  for (const [extension, source] of [
    ["details", `::: details [T]\n${use}\n:::\n`],
    ["tabs", `:::: tabs\n::: tab "A"\n${use}\n:::\n::::\n`],
    ["codeGroup", `::: code-group\n${use}\n:::\n`],
    ["listTable", `::: list-table\n- - ${use}\n:::\n`],
    // Ten chains in one document.
    ["details", `::: details [T]\n${use}\n:::\n\n`.repeat(10).trimEnd() + "\n"],
  ].filter(([extension]) => holders.includes(extension))) {
    const includes = { root: "/carve-root", file: "main.crv" };
    const options = { includes, extensions: [`carve.${extension}`] };
    let got;
    try {
      got = (await call({ call: "format", source, options }, { "/carve-root": root })).response;
    } catch (e) {
      got = { trap: String(e) };
    }
    const ends = got.ok?.diagnostics.filter(isEnd).length;
    if (got.ok?.source !== source || ends !== source.split(use).length - 1) {
      failed++;
      console.error("FAIL format of a held chain", kind, extension, got.trap ?? JSON.stringify(got).slice(0, 300));
    }
  }
}
const outside = await call(
  { call: "render", source: "{{ ../x.crv }}", options: { includes: { root: "/carve-root" } } },
  { "/carve-root": root },
);
if (outside.status !== 0 || !outside.response.ok?.html.includes("x.crv")) {
  failed++;
  console.error("FAIL include outside", JSON.stringify(outside.response));
}
console.log(failed ? `wasi smoke: ${failed} failed` : "wasi smoke: ok");
process.exit(failed ? 1 : 0);
