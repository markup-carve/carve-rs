# Rust engine reference

The Rust engine of the [Carve](https://markup-carve.github.io/carve/) markup language, version 0.2: parse, resolve, render HTML, format, lint, import and export. The crate is published as `carve-lang` and imported as `carve`; it also builds the `carve` command.

Carve 0.2 requires Rust 1.89 or newer.

Its public library is the module `carve::api`. The rest of the crate is engine internals: those modules are hidden from rustdoc and may change in any commit.

The calls follow `spec/0.2/tooling.md` (C2-T-005), spelled the Rust way (C2-T-001): `parseWithDiagnostics` becomes `parse_with_diagnostics`, `strictLosses` becomes `strict_losses`. Run `cargo doc --open` for the full reference.

## Install

```toml
[dependencies]
carve = { package = "carve-lang", version = "0.2" }
```

The `fs` feature (on by default) holds every code path that opens a file: the include resolver `api::fs`, the `includes.root` option of the JSON boundary and the `carve` command. With `default-features = false` the library opens no file, for sandboxed, WASM and browser hosts; a host then passes its own `Resolver`.

```toml
carve = { package = "carve-lang", version = "0.2", default-features = false }
```

## Calls

| `tooling.md` | Rust | Status |
|---|---|---|
| `parse` | `api::parse(input, &ParseOptions) -> Result<Tree, Error>` | available |
| `parseWithDiagnostics` | `api::parse_with_diagnostics` returns `ParseResult { tree, diagnostics, suppressed_diagnostics }` | available |
| `parseWithLayout` | `api::parse_with_layout` returns `LayoutResult { tree, diagnostics, suppressed_diagnostics, layout }`, where `layout` is a `SourceLayout` | available |
| `render` | `api::render(input, &RenderOptions)`, `api::render_tree(&Tree, &RenderOptions)` | available |
| `renderView` | `api::render_view(input, &RenderOptions)`, `Carve::render_view` and `Carve::render_view_tree` return a typed `RenderView` document with typed snippet origins; `carve ast --view render` exposes its JSON form on the CLI | available |
| `renderWithDiagnostics` | `api::render_with_diagnostics`, `api::render_tree_with_diagnostics` return `RenderResult { html, diagnostics, suppressed_diagnostics }` | available |
| `format`, `formatWithDiagnostics` | `Carve::format`, `Carve::format_with_diagnostics` (returns `WriteResult { source, diagnostics }`) | available |
| `write`, `writeWithDiagnostics` | `Carve::write`, `Carve::write_with_diagnostics` (returns `WriteResult`), `Carve::write_to(target, ...)` (returns `WriterResult { output, diagnostics, suppressed_diagnostics }`) | `html`, `carve`, `markdown`, `plain` and `ansi` built in |
| `lint` | `api::lint(input, &LintOptions) -> Result<LintResult, Error>`; `LintResult` carries `diagnostics` and `suppressed_diagnostics` (C2-T-024) | available |
| `prepareLint` | `api::prepare_lint(input, &LintOptions) -> Result<PreparedLint, Error>`; `PreparedLint::lint()` lints it with the captured options | available |
| `importDocument` | `api::import_document(input, HtmlImportOptions::default())` or `Carve::import_document` return `Imported { tree, source, diagnostics, suppressed_diagnostics }`. The option type selects HTML, Markdown, GFM, Djot or BBCode. `common` carries loss settings; HTML options carry node and depth budgets, while Markdown and GFM options carry published heading IDs. Another count is `Error::ImportInput` | available |
| `includeDependencies` | `api::include_dependencies(&Tree)` | available |
| `encodeTree`, `encodeEnvelope` | `api::encode_tree`, `api::encode_tree_with(&Tree, EncodeOptions)`, `api::encode_envelope` | available |
| `decodeTree`, `validateTree` | `api::decode_tree(&str, &TreeReadOptions)`, `api::validate_tree(&Tree, &TreeReadOptions)`; pass registered declarations in `TreeReadOptions::extensions` for custom required extensions | available |
| `migrateTree` | `api::migrate_tree(&str, &MigrateOptions)` returns `MigrationResult { tree, envelope, diagnostics, layout: SourceLayout }`; `envelope` is a `TreeEnvelope` for an input envelope (C2-A-178 to C2-A-180) | available |
| `positionOf` | `api::position_of(input, offset) -> Result<Position, Error>` (C2-T-041) | available |
| `diffTree`, `applyPatch` | `api::diff_tree(&Tree, &Tree) -> Result<JsonPatch, Error>`, `api::apply_patch(&Tree, &JsonPatch, &PatchOptions) -> Result<Tree, Error>`; `PatchOptions::fingerprint` binds the input tree and `PatchOptions::read.extensions` registers declarations for the result reader | available |
| `createReversibleTreePatch`, `applyReversibleTreePatch`, `summarizeTreeChanges` | `api::create_reversible_tree_patch`, `api::apply_reversible_tree_patch`, `api::summarize_tree_changes` take a trailing `&TreeReadOptions` and return an endpoint-bound serialized patch and typed changes (C2-T-070 to C2-T-073) | available |
| `assessTablePreservation`, `renderWithTablePreservation` | `api::assess_table_preservation` returns a typed, bounded four-target matrix report; `api::render_with_table_preservation` accepts source text or a typed tree and returns output, renderer diagnostics, and that report | available |
| `mergeTree` | `api::merge_tree(&Tree, &Tree, &Tree, &TreeReadOptions) -> Result<MergeResult, Error>`. `MergeResult` carries either a position-free tree or typed structural conflicts | available |
| `smartTypographyTree` | `api::smart_typography_tree(&Tree, TreeTypographyOptions) -> Result<Tree, Error>` returns a fresh tree whose prose text carries literal quotes, dashes and ellipses (C2-T-061). `TreeTypographyOptions::locale` picks the quote glyphs (English by default, matched as `carve.smartQuotes` matches it); `TreeTypographyOptions::extensions` registers declarations for the input check. Code, raw, math, autolinks, destinations, attributes and URL tokens in prose are unchanged | staged in the spec, available |
| `text`, `emphasis`, `strong`, `code`, `link`, `paragraph`, `heading`, `listItem`, `bulletList`, `orderedList`, `table`, `codeBlock` | `api::text`, `api::emphasis`, `api::strong`, `api::code`, `api::link`, `api::paragraph`, `api::heading`, `api::list_item`, `api::bullet_list`, `api::ordered_list`, `api::table`, `api::code_block` return owned `ast::Node` values (C2-T-082). Children take anything `IntoChildren`: a `&str`, a `Node`, or a `Vec` or array of nodes and strings; a string is a text node, and in `list_item` a paragraph. `BulletListOptions`, `OrderedListOptions` (`start`, `spacing`) and `TableOptions` (`header`) are chainable; `Tree::try_from_document` checks the document holding the nodes | staged in the spec, available |
| `createSourcePatch` | `SourceSnapshot::parse(source, &ParseOptions)` retains one source and layout; `api::create_source_patch(&SourceSnapshot, &Tree, &TreeReadOptions)` returns a verified `SourcePatchResult` | available |
| `applySourcePatch` | `api::apply_source_patch(source, &SourcePatch)` returns `String` for text input and `Vec<u8>` for byte input (`SourceMedium`). Version 2 patches use SHA-256 and ordered UTF-8 byte edits | available |
| `formatSourcePatch` | `api::format_source_patch(text_or_bytes, &FormatOptions)` gives a patch whose application equals `Carve::format` output | available |
| `renderDiff` | `api::render_diff(&Tree, &Tree, &RenderOptions) -> Result<String, Error>`; `Carve::render_diff` uses registered host renderers. The blocks of an expanded include are compared in its place, so a change in an included file is marked | available |
| `sourceFingerprint`, `treeFingerprint` | `api::source_fingerprint(&[u8])`, `api::tree_fingerprint(&Tree)`: `sha256:` and the hex SHA-256 of the source or of `encode_tree` | available |
| `headingId` | `api::heading_id(text, HeadingIds) -> Option<String>`: the generated id without the duplicate suffix, `None` under `off` | available |
| `VERSION`, `SPEC_VERSION`, `NODE_TYPES` | `api::VERSION`, `api::SPEC_VERSION`, `api::NODE_TYPES` from the pinned `ast-schema.json` | available |

`input` is anything that converts into `api::Input`: `&str`, `&String`, `&[u8]` or `&Vec<u8>`. Bytes are never refused for their encoding (C2-B-218).

```rust
use carve::api::{self, RenderOptions};

let opts = RenderOptions::default();
let html = api::render("Hello *world*", &opts)?;
let tree = api::parse("# Title", &opts.parse_options())?;
let json = api::encode_tree(&tree);
let again = api::decode_tree(&json, &api::TreeReadOptions::default())?;
assert_eq!(api::render_tree(&again, &opts)?, api::render("# Title", &opts)?);
# Ok::<(), carve::api::Error>(())
```

Owned AST child and fallback fields use `api::ast::Children`. It dereferences
to `[Node]`, supports mutable list operations, and converts to or from
`Vec<Node>` with `.into()`.

The owned node types (`api::ast`) have no serde impls: `api::decode_tree` and
`api::encode_tree` are the only JSON form of a tree, so every tree a host reads
passes the reader checks (C2-A-188) and every tree it writes is the canonical
JSON (C2-A-217). A position is `api::ast::Pos`; its `file` names the included
file a node came from and is `None` for the top-level source (C2-A-142,
C2-N-019). Extension renderers and code-block callbacks receive these
owned nodes too.

## Editor sessions

`api::incremental` is unstable: it needs the `unstable-incremental` feature, no 0.2 clause specifies it, and any release may change it.

- `parse_snapshot(source)` and `parse_snapshot_with_prior_tree(source, &tree)` return `Result<IncrementalParse, api::Error>`. `IncrementalParse` holds `layout` (a `SourceLayout`), `snapshot`, `changed_source`, `reused_previous_tree` and `parsed_source_bytes`; `tree()` is the parsed tree.
- `reparse(&snapshot, &[TextChange])` applies nonoverlapping UTF-8 byte-range edits in the previous snapshot's coordinates and returns the next `IncrementalParse`. It borrows the snapshot, so a refused change list, an `Error::Option` naming `changes`, leaves it usable.
- The tree and layout equal a fresh `api::parse_with_layout` of the new source. The prior-tree form carries the core `id` fields of the given tree (C2-A-227) to uniquely matched nodes across reparses; a plain parse has no ids. An edit inside a document of one-line plain paragraphs parses only the edited paragraph.

```rust
use carve::api::incremental::{TextChange, parse_snapshot, reparse};

let first = parse_snapshot("first\n\nsecond")?;
let edit = TextChange::new(7..13, "revised");
let next = reparse(&first.snapshot, &[edit])?;
assert_eq!(next.snapshot.source(), "first\n\nrevised");
assert!(next.reused_previous_tree);
# Ok::<(), carve::api::Error>(())
```

For append-only input, `api::StreamingSession::new(options)` returns a session
with `append`, `snapshot` and `finish`. Each append accepts
text or bytes, including a byte chunk ending inside a UTF-8 character. Its
snapshot owns the resolved tree, complete HTML and zero-based indexes of
top-level blocks whose tree value or HTML changed. A later definition can mark
an earlier block as changed. `snapshot` and `finish` return an empty `changed`
list, and `append` after `finish` returns an option error naming `session`.

```rust
use carve::api::{StreamingOptions, StreamingSession};

let mut session = StreamingSession::new(StreamingOptions::default())?;
let first = session.append("See [target][].\n\n")?;
assert_eq!(first.html, "<p>See [target][].</p>");
let second = session.append("[target]: /later")?;
assert_eq!(second.changed, vec![0, 1]);
assert_eq!(second.html, "<p>See <a href=\"/later\">target</a>.</p>");
assert_eq!(first.html, "<p>See [target][].</p>");
# Ok::<(), carve::api::Error>(())
```

## Options

For import calls, pass an owned `HtmlImportOptions`, `MarkdownImportOptions`, `GfmImportOptions`, `DjotImportOptions`, or `BbcodeImportOptions`. Each has `common: CommonImportOptions` for loss settings, and the type selects the format. For export, `export::to_markdown`, `to_plain_text`, and `to_ansi` accept `MarkdownExportOptions`, `PlainTextExportOptions`, and `AnsiExportOptions`; their `common: CommonExportOptions` holds shared settings.

`Carve::enable_standard` accepts a `StandardExtension` enum value, generated from the pinned extension catalog. `WriteOptions::with_writer_extensions` accepts `WriterExtension` values, including child names such as `carve.tab` that the writer accepts but the host cannot enable alone. `SourceLayout::record()` exposes a typed `LayoutRecord` with node facts, and `SourceLayout::from_record()` builds a sidecar from them; `TreeEnvelope::document()` and `extensions()` expose a migration result without decoding its JSON. `TreeChange::node_type` is a schema-generated `NodeType`. Resolver `Request::options` is an `api::ast::IncludeOptions` value with typed members. The new option structs and enums are `#[non_exhaustive]`.

`api::prepare_lint` retains a resolved document, the parse record, and lint
findings. The handle owns its results and the options used to produce them, so
`PreparedLint::lint()` takes no options. The
document and parse record come from the parse the lint itself runs, so preparing
costs one lint and no separate parse. Inspect `document()`, `diagnostics()` (the
parse record) and `suppressed_diagnostics()` (the include diagnostics the record
cap left out) before or after linting it:

```rust
use carve::api::{self, LintOptions};

let options = LintOptions::default();
let prepared = api::prepare_lint("Hello\n", &options)?;
assert!(!api::encode_tree(prepared.document()).is_empty());
assert_eq!(prepared.lint(), api::lint("Hello\n", &options)?);
# Ok::<(), api::Error>(())
```

`api::ParseOptions` holds the settings `parse` reads (`positions`, `heading_ids`, `includes`, `profile`). `api::RenderOptions` holds the render options of `data/options.json` (`heading_ids`, `mode`, `profile`, `raw_html`, `url_policy`, `labels`, `includes` and the rest); a render from source parses with `RenderOptions::parse_options()`. `labels` is a `Labels` struct with the fifteen core keys as fields and qualified extension keys such as `carve.spoilerBlock` in `extensions`; `Labels::set` refuses an unknown core key.

`api::LintOptions` holds `rules` (a rule id to `RuleSetting::On` or `Off`), `platforms` (`Platform::Github`), `upgrade`, `heading_ids` and `includes`; `carve lint --heading-ids MODE` uses that same heading ID policy for fragment links. Migration notices are rules with default `upgrade` in [the lint catalog](../spec-data/lint-rules.json), including `deprecated-bare-underline` and `sigil-after-letter`. They are off by default for a 0.2 document. They run when the line-1 frontmatter declares a version below 0.2 (`carve: 0.1` or `carve-version: 0.1.13`), or under `upgrade` (`carve lint --upgrade`); `rules` still turns each one on or off by id and wins over both (C2-W-156). The separator row of a pasted Markdown table is no migration notice: `markdown-table-separator-row` reports it by default when every cell has three or more hyphens, and `deprecated-separator-row` reports only rows with a shorter cell.

The JSON `importDocument` call accepts `labels` for generated accessible names, such as `admonitionNote`; `HtmlImportOptions::labels` takes the same `Labels` for Rust callers. Pass the map the HTML was rendered with, and an HTML import drops a tabs or code-group name generated from `tabsGroup` or `codeGroup` instead of keeping it as an authored `aria-label`. A key left out keeps its English default; an unknown key is `Error::Option`. `api::FormatOptions` holds `align_tables`, `normalize`, `extensions` and `heading_ids` for source formatting. Its `includes` field is refused: a format call expands no include, so a value other than `None` returns `Error::Option` with the reason `unread-option` (C2-N-005). `api::WriteOptions` holds `align_tables`, `extensions` and the layout sidecar (`Option<SourceLayout>`) for tree writing. HTML uses `RenderOptions`, and Markdown, plain-text and ANSI targets use `MarkdownExportOptions`, `PlainTextExportOptions` and `AnsiExportOptions` through `Carve::write_to`. Passing settings for a different target stage returns `Error::Option`.

Markdown and GFM import leave every dollar literal by default. `MarkdownImportOptions::math` or `GfmImportOptions::markdown.math` (JSON option `math`, flag `carve import --math`) reads dollar math with the 0.1 rules: `$$x$$` is display math anywhere in a paragraph, `$x$` is inline math when its body neither starts nor ends with whitespace and no digit follows the closer, a bare number such as `$3.50$` stays text, and `` $`x`$ `` is inline math of the code content. HTML, Djot and BBCode import refuse the option.

`MarkdownImportOptions::dialect` or `GfmImportOptions::markdown.dialect` (`api::MarkdownDialect`) holds the other 0.1 Markdown dialect switches, each also a JSON option of the same name: `highlight` reads `==x==` as a highlight, `superscript` reads `^x^` as a superscript, `inlineFootnotes` reads `^[body]` as an inline footnote, `attributes` reads `[text]{...}` as a span and gives a `{...}` list glued behind an inline element, or alone on the line above a block, to that element, and `fencedDivs` reads `:::` lines as Carve div fences. A list or fence takes the meaning Carve gives it. `abbreviations` (`api::Abbreviations`: `Auto`, `On`, `Off`) reads `*[ABBR]: expansion` definitions; `Auto`, the default, is on for GFM and off for Markdown. HTML, Djot and BBCode import refuse every switch.

For a Markdown tree, `carve import --from gfm --directory SOURCE --output TARGET` converts `.md` and `.markdown` files to `.crv`, rewrites verified local links, copies other files, and writes `migration-report.json`. The destination must not exist and must be outside the source tree. The run imports each document with `GfmImportOptions::default()`; its per-file helpers are not public API.

Public options and result types are non-exhaustive. Start with `RenderOptions::default()` (or another option type's `Default`) and assign public fields; construct diagnostics with `Entry::new` and extension declarations with `ExtensionDeclaration::new`. Match public enums with a wildcard arm. The generated `api::ast` module also re-exports its field enums, including `XrefDisplay`.

Typed structs cannot carry an unknown option, so the refusals of C2-H-137 happen where options arrive as data: the JSON boundary refuses an unknown option, a value outside the option's range, and an option that no stage of the call reads (`alignTables` on `render`, for example). `api::lint` checks rule ids against the `lint` channel of `data/lint-rules.json` in both forms, so a parse code such as `include-not-found` in `rules` is `Error::Option`: lint always reports parse findings. `LintResult::suppressed_diagnostics` (`suppressedDiagnostics` in the JSON result) counts the include failures past the cap of 100, 0 where none were held back; the typed `RuleSetting` and `Platform` admit only the values of `data/options.json`, and the JSON boundary refuses any other string.

Includes use the resolver of `includes.md`:

`api::fs::resolver(root)` takes an absolute root and refuses a relative one with `RootError::NotAbsolute`. It permits absolute include paths that resolve inside the root. Use `api::fs::resolver_with(root, false)` to refuse every absolute include path before reading it. The command line uses the default, which permits contained absolute paths.

`Includes` also holds limits a host can lower and not raise: `depth` (16 levels), `bytes` (8,388,608 bytes of included text) and `count` (1,000 includes per expansion, refused ones too). Past `bytes` or `count` an include stays unexpanded and reports `include-budget`.

```rust,no_run
use carve::api::{self, Includes, RenderOptions};
use carve::api::fs::resolver;

let root = std::env::temp_dir().join(format!("carve-include-example-{}", std::process::id()));
std::fs::create_dir_all(&root).expect("create include root");
std::fs::write(root.join("intro.crv"), "Welcome to Carve.\n").expect("write include");
let mut opts = RenderOptions::default();
opts.includes = Some(Includes::new(resolver(&root).expect("readable root")));
let tree = api::parse("{{ intro.crv }}", &opts.parse_options())?;
for dependency in api::include_dependencies(&tree) {
    println!("{} read={}", dependency.path, dependency.file.is_some());
    assert!(dependency.file.is_some());
}
assert_eq!(api::render_tree(&tree, &opts)?, "<p>Welcome to Carve.</p>");
# Ok::<(), carve::api::Error>(())
```

A host with its own storage passes any `Resolver`, a function from an `api::Request` to an `api::IncludeAnswer` (the file's bytes and id) or an `api::Cause`.

## Errors

Every call returns `api::Error`. Its variants are the library errors of C2-T-040 and carry the fields of their row of the spec error table (`data/errors.json`, C2-T-080), plus `ProseMirror` for the editor bridge. `spec_name()` gives the error name, `category()` the `ErrorCategory` and `category().status()` the exit status. `path()` gives the RFC 6901 pointer of what an option, tree, patch or sidecar error names (`/profile`, `/children/0/type`), and `reason()` the reason code. The JSON boundary writes the same fields beside `name`, `category`, `status` and `message` (C2-A-167).

| Variant | `spec_name()` | `category()` | Fields |
|---|---|---|---|
| `Option` | `CarveOptionError` | `usage` | `option`, `path`, `reason: OptionErrorReason` |
| `Input` | `CarveInputError` | `input-invalid` | `profile: Profile`, `limit` |
| `Render` | `CarveRenderError` | `render-loss` | `diagnostics` |
| `Tree` | `CarveTreeError` | `ast-json-invalid` | `TreeError { path, reason: TreeErrorReason }` |
| `Write` | `CarveWriteError` | `writer-refused` | `target`, `diagnostics` |
| `ImportInput` | `ImportInputError` | `import-input-invalid` | `from: ImportFormat`, `reason: ImportInputReason` |
| `ImportLimit` | `ImportLimitError` | `import-input-invalid` | `from`, `option: ImportLimitOption`, `limit` |
| `Patch` | `CarvePatchError` | `ast-json-invalid` | `path`, `reason: PatchErrorReason` |
| `ReversiblePatch` | `CarveReversiblePatchError` | `ast-json-invalid` | `path`, `reason: ReversiblePatchReason` |
| `SourcePatch` | `CarveSourcePatchError` | `ast-json-invalid` | `path`, `reason: SourcePatchErrorReason` |
| `Merge` | `CarveMergeError` | `ast-json-invalid` | `reason: MergeErrorReason` |
| `Layout` | `CarveLayoutError` | `ast-json-invalid` | `path`, `reason: LayoutErrorReason` |
| `Preservation` | `CarvePreservationError` | `render-loss` | `report` |
| `Export` | `CarveExportError` | `render-loss` | `diagnostics`, `suppressed_diagnostics` |
| `ProseMirror` | `CarveProseMirrorError` | by `reason`, see the [ProseMirror section](#prosemirror--tiptap-bridge) | `pointer`, `reason: ProseMirrorErrorReason` |

Every variant with fields, every reason enum and `Error` itself are `#[non_exhaustive]`: a later version may add a variant, a field or a code, so match with `..` and a `_` arm. A reason's `as_str()` is its code, and the prose stays in the `Display` text. A host callback such as a renderer refuses with `Error::option(name, message)`.

## Diagnostics

A record entry is `api::Entry` with the library fields of C2-T-020: `code`, `severity`, `channel`, `message`, and, where they apply, `path`, `range` (`start_offset` and `end_offset` in UTF-8 bytes), `file` and `foreign_type`. It serializes with the spec's camelCase names. Include entries past `include_diagnostics` (100) are held back and counted in `suppressed_diagnostics` (C2-T-024).

A GFM import (`ImportFormat::Gfm`) adds one entry per Markdown construct on the `import-assessment` channel, ahead of its losses. Its code is `markdown-` plus the construct (`markdown-link`, `markdown-gfm-footnote-definition`), and `assessment` (`api::Assessment`) adds `sourceLine` (1-based line in the input), `fidelity` (`preserved`, `normalized`, `degraded` or `dropped`) and `confidence` (`exact`, or `inferred` when a loss of the import is laid on it). A kept construct has severity `info`; a degraded or dropped one `warning`. `carve import` leaves these entries out of its output, and `carve import --directory` puts them in `migration-report.json` without marking the file for review.

## Writers

`api::Writer` is one interface for every output format that writes a resolved tree: a target name, `write(&Tree, &WriteOptions) -> Result<WriterResult, Error>`, and the provided `write_with(&Tree, WriteTargetOptions)`, which `Carve::write_to` calls; its default hands tree options to `write` and refuses the rest. The built-in writers are `HtmlWriter::default()`, `CarveWriter::default()` and `ExportWriter::new(Target)`. `Carve::new()` has the built-in writers `html`, `carve` and the exports `markdown`, `plain` and `ansi`. Register more with `Carve::register_writer`; a second writer for the same target, or a writer that takes one of the three export names, is refused. `Carve::write_to` accepts `&WriteOptions` for Carve and custom tree writers, `&RenderOptions` for HTML, and `&MarkdownExportOptions`, `&PlainTextExportOptions` and `&AnsiExportOptions` for the corresponding targets. It refuses settings from a different stage and an unknown target with `Error::Option`; the unknown-target message lists the known targets.

## Exports: Markdown, plain text and ANSI

`carve::export` writes a 0.2 tree as Markdown (CommonMark with the GFM tables, task lists, strikethrough and footnotes), as plain text, or as text styled with ANSI escape sequences for a terminal. It ports carve-js `@markup-carve/carve/export` (`docs/export.md` there lists the Markdown fallbacks and the loss codes). Each format has one call that returns the text and the losses of the run in one `Exported` value:

```rust
use carve::api::{self, ParseOptions};
use carve::export::{self, MarkdownExportOptions, PlainTextExportOptions, AnsiExportOptions};

let tree = api::parse("= Notes\n\nSee *this* and </#Notes>.\n", &ParseOptions::default())?;
let md = export::to_markdown(&tree, &MarkdownExportOptions::default())?;
assert_eq!(md.output, "# Notes\n\nSee **this** and [Notes](#notes).\n");
assert_eq!(export::to_plain_text(&tree, &PlainTextExportOptions::default())?.output, "Notes\n\nSee this and Notes.\n");
let ansi = export::to_ansi(&tree, &AnsiExportOptions::default())?;
assert!(ansi.output.contains("\x1b[1mthis\x1b[0m"));
# Ok::<(), carve::api::Error>(())
```

`CommonExportOptions` holds `smart_typography` (default true), `strict_losses`, `url_policy`, `profile`, and `max_losses` (default 100). Each target-specific struct has a `common` field. `export::to_markdown`, `to_plain_text`, and `to_ansi` return `Exported { output, diagnostics, suppressed_diagnostics }`. Under `strict_losses`, the error is `Error::Export` with the first losses and the omitted count. Registry writers keep every loss. The losses are entries of the `render-loss` channel with the node pointer. `Carve::write_to` accepts the same target-specific option struct as the direct function. Markdown owns `heading_shift`, `social` and `roundtrip`; ANSI owns `use_colors`. `use_colors: Some(false)` keeps terminal layout without SGR sequences. `EXPORT_TARGETS` and `EXPORT_LOSS_CODES` are slices. The CLI command `carve render --to markdown|plain|ansi FILE` writes the other formats; `render --to ansi --no-color` turns styling off. `MarkdownExportOptions::roundtrip` (flag `render --to markdown --roundtrip`) writes flattened colon-fence carriers in comments for GFM reimport. The Markdown export writes no abbreviation definition: each use carries the expansion in its `<abbr>`, and a definition without such a use is reported as `markdown-abbreviation-dropped`. Markdown read back into Carve has no definition, so a use added to the Markdown file later gets no expansion. The export writes only the leading frontmatter of the document. Every other metadata block, such as the frontmatter of an included file, is left out and reported as `markdown-metadata-dropped`, so `--strict-losses` fails on it (C2-T-086).

The `codeBlockRenderer` render option is `RenderOptions::code_block_renderer`: a `CodeBlockRenderer` wrapping a host function from a `CodeBlockRequest` (the owned `api::ast::CodeBlock` as `node` and the block's default HTML as `default_html`) to the HTML written in its place, or `None` for the default (C2-H-206, C2-H-207). It runs for every ordinary code block, in containers and expanded includes too, but not for a raw block, a code span or a block outside the profile.

## ProseMirror / Tiptap bridge

`carve::api::prosemirror` converts a 0.2 tree to a ProseMirror document and back, in the schema of the carve-grammars Tiptap kit (`tiptap/tree.js`). It ports the carve-php bridge function for function: for the same tree both engines write the same ProseMirror document (as JSON values; this crate writes object keys in sorted order) and save the same source. A destination holds no whitespace: a save removes spaces, tabs and line feeds at the edges of a link's `href` and an image's `src` and percent-encodes them elsewhere.

```rust
use carve::api::{Carve, ParseOptions, WriteOptions};
use carve::api::prosemirror::{from_prosemirror, to_prosemirror, ProseMirrorOptions};

let carve = Carve::new();
let options = ProseMirrorOptions::default();
let tree = carve.parse("== Notes\n\nSome *bold* text.\n", &ParseOptions::default())?;
let doc = to_prosemirror(&tree, &options)?;
assert_eq!(doc.doc.name, "doc"); // Typed PmNode; doc.json() is for setContent().

let saved = from_prosemirror(&carve, &doc.json(), &options)?; // from editor.getJSON()
assert_eq!(carve.write(&saved.tree, &WriteOptions::default())?, "== Notes\n\nSome *bold* text.\n");
assert!(saved.ignored.is_empty());
assert_eq!(saved.pointer_for("/children/1/children/1"), Some("/content/1/content/1/marks/0"));
# Ok::<(), carve::api::Error>(())
```

`from_prosemirror` reads the tree with the host's extension declarations, so a tree that needs a registered extension saves through the host that registered it.

- `to_prosemirror` renders a tree; a node the editor content model cannot hold becomes a `carveBlock` or `carveInline` atom carrying it whole. A link or image destination the URL policy denies is null in the attribute the editor renders and kept in `carve`; `ProseMirrorDoc::blanked` lists them, and `ProseMirrorDoc::json()` gives the document as JSON text.
- `from_prosemirror` accepts JSON text, a `serde_json::Value`, or a typed `PmNode`. It returns a checked `Tree` with `origins` (the loaded block index for each saved top-level block), `pointers` (tree paths to editor JSON pointers), and `ignored` (editor attributes the mapping did not read). `pointer_for` walks up to the nearest known ancestor. `Carve::write` gives the canonical source.
- An invalid editor node or mapping returns `api::Error::ProseMirror { pointer, reason, message }`. A callback can return `Error::prosemirror_document("", message)`; the bridge fills in the editor pointer. Tree reader and option errors retain their own `api::Error` variants.
- `ProseMirrorOptions::mapping` holds typed `Declared` or `Callback` entries. Use `Declared::new(Placement::Inline, "class")` for an inline node or mark. `attributes` lists values preserved in Carve; `ignored_attributes` lists values deliberately left out and reported in `ignored`. `ToTree` receives a `PmNode` and returns an owned `ast::Node`; `FromTree` borrows an `ast::Node` and returns a `PmNode`. Child conversion through `Context::blocks` and `inlines` is typed in each direction.
- Every mapped host mark receives `carve: {$id, $depth}` when loaded. The bridge records this metadata regardless of a mark mapping's `carve` flag; the flag remains accepted for compatibility. The kit adds the `carve` schema attribute to mapped editor marks, so a mark mapping cannot list `carve` among its preserved attributes. On save, an id and the editor-owned attributes together identify a mark, so an edit to part of a link or host span is kept. Older editor JSON without metadata takes the lowest free host depth above marks already open, and its first save may rewrite mark nesting once.
- The default kit handles Tiptap `strike` and `link` marks. Each text range carries at most one mark of each type.
- `carve_type_for` gives the tree type of a kit node or mark name; `prosemirror_names` lists every pair as a `KitName` (`prosemirror`, `tree_type`).
- Bridge errors use `api::Error::ProseMirror`. Invalid mappings have reason `invalid-mapping` and category `usage`; invalid editor input has `invalid-document` and `import-input-invalid`; a refusal while rendering a tree has `render-refused` and `render-loss`.

Content from a stock Tiptap editor saves too: `colspan` and `rowspan` become the Carve spans, leading header rows become the head, a block-level `image` is an image paragraph, and an image with no alt text saves as `![](src)`. A Mention extension's `mention` node saves as the mention its `id` names, or its `label` when there is no `id` (`@alice`); a name that `@name` does not read back as one mention is written as text (`\@Lea Thompson`). Text kept directly in a table cell is the cell's paragraph. Documents saved by the 0.1 kit also load for its inline nodes `carveMention`, `carveTag` (`#name`), `carveLiteral` and `carveCommentInline`.

Carve source has no place for the `extensions` list of a document. When the written source does not give a declaration back, `write_with_diagnostics` reports `field-unspellable` at `/extensions` and `write` returns `Error::Write` (C2-W-167). Pass the extensions of the parse in `WriteOptions::extensions`, and a parsed tree is written without this loss.

A `colspan` above 1,000 is written as 1,000 columns. The tree keeps the count, `write_with_diagnostics` reports `field-unspellable` at the `colspan`, and `write` returns `Error::Write` (C2-W-145). A cell loaded with more `<` cells keeps them until a cell or row is added to its table or a span is changed. With such a count, the tree of the table has counts and no `<` or `^` cells; the writer adds them.

HTML import clamps `colspan` to 1,000 before building a table. To bound a caller's import, set `HtmlImportOptions::max_nodes` and call `Carve::import_document(html, &options)`. Parsed HTML nodes and every table slot covered by spans count toward `max_nodes`; exceeding it returns `Error::ImportLimit` without a tree. The JSON `importDocument` call accepts `"maxNodes"` in `options` for HTML and reports `ImportLimitError` on overflow. `HtmlImportOptions::max_depth` also bounds nesting: an element of the body's top level stands at depth 1, `html`, `head` and `body` do not count, and text and comments are leaves. A deeper element returns `Error::ImportLimit` with `option` `MaxDepth`. The JSON call reads `"maxDepth"` next to `"maxNodes"`, and its `ImportLimitError` names the budget in `option` (`maxNodes` or `maxDepth`) and its value in `limit`. Both budgets run before the engine's own depth guard. HTML nested past that guard (616) is not parsed to its end, so a budget is named when the part read by then exceeds it.

## Extensions

`api::extension` is the extension host of `extensions.md`, frozen as of 0.2.1. A host registers an `Extension`: its `ExtensionDeclaration`, a renderer per `Channel` and an optional `DocumentTransform`.

A renderer returns one `Output` node (C2-X-083): an `Element` with attributes and children, `Output::text`, `Output::fragment`, the `Content` that `RenderContext::blocks` and `inlines` return, or `Output::raw`. The host checks the output (C2-X-084) and writes it (C2-X-085), so a renderer never escapes anything itself:

```rust
use carve::api::{self, Carve, Channel, Element, Error, Extension, ExtensionDeclaration, RenderOptions, Output, RenderContext, Renderer};

struct Note;

impl Renderer for Note {
    fn render(&self, node: &api::ast::Node, cx: &RenderContext<'_>) -> Result<Output, Error> {
        let api::ast::Node::BlockExtension(note) = node else {
            return Err(Error::option("note", "not a block extension"));
        };
        Ok(Element::new("aside")
            .with_attributes(cx.attributes(node))
            .with_attribute("title", "Tom & Jerry")
            .with_child(cx.blocks(&*note.fallback))
            .into())
    }
}

let mut carve = Carve::new();
carve.register_extension(
    Extension::new(ExtensionDeclaration::new("ex.note", "1")).with_renderer(Channel::Interactive, Note),
)?;
let tree = api::decode_tree(r#"{"type":"document","astVersion":"3.0",
  "extensions":[{"name":"ex.note","version":"1","required":false,"slots":[]}],
  "children":[{"type":"block_extension","name":"ex.note","version":"1","children":[],
    "fallback":[{"type":"paragraph","children":[{"type":"text","value":"Hi"}]}]}]}"#,
  &api::TreeReadOptions::default())?;
assert_eq!(
    carve.render_tree(&tree, &RenderOptions::default())?,
    "<aside title=\"Tom &amp; Jerry\"><p>Hi</p></aside>"
);
# Ok::<(), carve::api::Error>(())
```

The render calls of a host with extensions (`Carve::render`, `render_with_diagnostics`, `render_tree`, `render_tree_with_diagnostics`) work in this order:

1. The document transforms run in registration order, each on a copy of the resolved view, and each sees the result of the one before (C2-X-053). A transform whose view gives an authored id to a second node fails (C2-X-055).
2. Each qualified extension node is rendered by the renderer of the channel that `RenderOptions::mode` selects: `Channel::Interactive` for `interactive`, `Channel::BuildTime` for `static` (C2-X-052). With no renderer in that channel the fallback is written and `extension-fallback-rendered` reported (C2-X-035).
3. A failing transform keeps its input view and reports `extension-transform-failed`. A failing renderer, or output that fails the check, writes the fallback and reports `extension-renderer-failed`. Both entries name the extension (C2-X-050).

The check refuses a malformed element or attribute name, a repeated attribute, children on a void element, `script`, `style`, `iframe`, `object` and the other refused elements, output nested deeper than `MAX_OUTPUT_DEPTH` (256), and `Output::Raw` from an extension registered without `Extension::with_trusted_raw(true)` (C2-X-086). When writing, the host drops event handler attributes, applies the URL policy to `href`, `src` and the other URL attributes (`destination-denied`), filters `style`, replaces control characters and maps `idPrefix` onto ids, id references and `name`, so a renderer writes unprefixed ids.

`RenderContext` holds the render host members of C2-X-033: `blocks` and `blocks_at` (block content, at the node's depth or a given one), `inlines`, `plain_text`, `attributes` (the node's attributes as `Attribute` pairs in core writer order), `next_id` (a control id no authored or earlier id takes, C2-X-048), `labels`, `profile`, `url_policy`, `mode`, `source_lines`, `block_depth` and `captioned`. A renderer reads a slot from the node itself: `BlockExtension::slot("body")` gives the slot's typed nodes, which `blocks` and `inlines` take as they are. `source` is a typed `ExtensionSource`, `payload` a list of `ExtensionPayload` (`format` and `value`) and `props` a JSON object. `Output::from_value` reads the JSON spelling of C2-X-083, as a binding or the conformance corpus gives it. With no extension registered the host methods are the free functions, so the output does not change.

Over JSON, `host.documentTransforms` registers transforms that need no host code: each `{"name", "after", "insert"}` inserts the node `insert` after the node at the JSON pointer `after`. This is the form of the conformance host:

```json
{"call":"render","tree":{"type":"document","astVersion":"3.0","children":[{"type":"paragraph","children":[{"type":"text","value":"Hi"}]}]},"host":{"documentTransforms":[{"name":"sample.insert","after":"/children/0","insert":{"type":"paragraph","children":[{"type":"text","value":"There"}]}}]}}
```

`Carve::enable_standard(StandardExtension::Tabs, StandardOptions::new().with_renderer(true))` enables the standard `carve.tabs` extension (C2-X-039): its matcher claims `tabs` divs, and with the renderer its standard renderers render them. `StandardOptions::with_tabs_mode(TabsMode::Aria)` and `with_citation_mode(CitationMode::AuthorDate)` select the host modes of the tabs and `carve.cite` renderers. Over JSON, the option `extensions` names it and `renderers` maps it to `"standard"`:

```json
{"call": "render", "source": ":::: tabs\n::: tab \"First\"\nHello.\n:::\n::::\n", "options": {"extensions": ["carve.tabs"], "renderers": {"carve.tabs": "standard"}}}
```

The standard tabs renderer defaults to CSS radio controls. Set `"renderers": {"carve.tabs": {"standard": {"mode": "aria"}}}` for buttons and tab panels with WAI-ARIA roles. Static rendering writes titled sections in either mode. Authored `role`, `aria-label` and `aria-labelledby` on the tabs wrapper replace the corresponding generated attributes.

The same call enables the other standard extensions:

- `carve.wiki` and `carve.cite` claim `:wiki[...]` and `:cite[...]` (C2-X-057, C2-X-058). Without their renderers the content renders as plain text and attributes such as `locator` stay on the node.
- `carve.imgFence.img` and `carve.imgFence.image` claim `img` and `image` code fences whose body is SVG (C2-X-059). Their standard renderer writes one `<img>` with a sanitized `data:image/svg+xml` URL; SVG it cannot sanitize keeps the code block and reports `extension-renderer-failed`.
- `carve.fencedRender.<word>` for `mermaid`, `d2`, `dot`, `graphviz`, `wavedrom`, `abc`, `plantuml`, `puml`, `vega-lite` and `chart`: the diagram fence of that word as `<pre class="mermaid" role="img" aria-label="mermaid">` with the escaped source (`vega-lite` and `chart` as a JSON `<script>` in a `<div>`), for a client library to draw.
- `carve.mathBlock`: a `math` fence as `<div class="math display" role="math">\[...\]</div>`.
- `carve.codeGroup`: a `code-group` div whose body is code blocks as one switcher (radio inputs; one headed section per panel in `static` mode).
- `carve.codeCallouts`: a document transform that turns a trailing `<n>` on a code line into a callout bubble and a following `<n> text` paragraph into its list.
- `carve.details`: a `details` div as `<details>` with its title as `<summary>` (`Details` without one), expanded in `static` mode.
- `carve.spoiler`: `:spoiler[x]` as `<span class="spoiler">` and a `spoiler` div as `<details class="spoiler">`; `static` mode reveals both.
- `carve.wiki` with its standard renderer: `:wiki[Page#anchor|Display]` as a link through a slug of the page, which the URL policy must allow (C2-X-057). `wikilinks` takes a URL generator, the link classes and `new_window`.
- `carve.cite` with its standard renderer: the citations bundle (C2-X-058). A `:cite[key]` whose keys all have an entry in a `references` or `bibliography` directive renders as a numbered link (`[1]`), and the directive lists every entry in source order. A key without an entry keeps its text. `citations` takes the mode (`numbered` or `author-date`) and a CSL-JSON pool.
- `carve.listTable`: a `list-table` div whose body is a list of row lists as a `<table>`; `header-rows`, `header-cols`, `footer-rows`, `aligns`, `valigns` and `widths` on the div, `header-row`, `header`, `align` and `valign` on a cell, `<` and `^` cells join the cell to their left or above.
- `carve.colorSwatch`: `:color[value]` as a swatch beside the value when the value is a hex color, an `rgb`/`hsl` function or a named color; `{contrast}` writes the value on its color instead. `color_swatch` takes the chip position, shape, `tint` and `reveal`.
- `carve.semanticSpan`: `[x]{kbd}` as `<kbd>`, and the other keys of `SEMANTIC_SPAN_KEYS` as their elements.
- `carve.autolink`: bare URLs and email addresses as links. `carve.externalLinks`: `rel="noopener noreferrer"` and `target="_blank"` on `http` and `https` links.
- `carve.headingNumbers`: a section number before each heading. `carve.headingPermalinks`: a permalink in each heading. `carve.headingReference`: the class `heading-ref` on a link that a heading resolves.
- `carve.toc`: a table of contents at the top of the document. `carve.tocPlacement`: the table of contents where a `toc` directive stands.
- `carve.glossary`: `:term[x]` as a link to its entry in a `glossary` directive. `carve.index`: `:index[x]` as an invisible marker, listed with a link back in an `index` directive.
- `carve.smartQuotes`: the quote glyphs of a locale.
- `sanitize_svg` is no extension but the standalone sanitizer the 0.1 crate exported: it takes SVG source and `SanitizeSvgOptions` (`allow_style`, `allow_links`, `allow_animation`, `allow_external_images`, `url_policy`) and returns the sanitized SVG with `ok` false when the input is not one well-formed `<svg>` root. Its output bytes equal carve-php `SvgSanitizer`.
- `carve.tabNormalize` (tabs in code as two spaces; `TabNormalizeOptions::with_width` for another width) and `carve.inlineFootnotesToParentheses`: document transforms of the render view. `default_attributes` adds attributes per node type under the authored ones and has no JSON form.

- `carve.tableChart` (`table_chart`): a document transform that draws a chart from each pipe table with the attribute `chart=bar`, `chart=line` or `chart=pie` (C2-X-091). It writes a `<figure class="chart-figure">` with the caption, the same Chart.js marker as the `chart` fence, and the table. The first column holds the labels, and each further column is a data series with its header cell as the name. `TableChartOptions` takes `table` (`ChartTable::Visible` or `ChartTable::Details`), the `summary` of the details element and `build`, which draws the chart in `static` mode. A table that cannot be drawn, such as one with a merged cell or a value that is no plain number, stays the core table and reports `extension-fallback-rendered` with the reason at the cell, row or table. A panel of a figure group and a table inside another chart table always stay tables. The options are for hosts that register the factory; `enable_standard`, the JSON form and `--extensions` use the defaults:

```rust
use carve::api::{Carve, RenderOptions, extensions};

let mut carve = Carve::new();
carve.register(extensions::table_chart(extensions::TableChartOptions::default()))?;
let source = "{chart=bar}\n|= Quarter |= Sales |\n| Q1 | 120 |\n| Q2 | 135 |\n";
let html = carve.render(source, &RenderOptions::default())?;
assert!(html.contains(r#"{"type":"bar","data":{"labels":["Q1","Q2"],"datasets":[{"label":"Sales","data":[120,135]}]}}"#));
# Ok::<(), carve::api::Error>(())
```

These come from `api::extensions`, the matcher surface of C2-X-005 to C2-X-031 with the ported carve-js standard extensions. A factory returns a `Bundle` of extensions and matchers that `Carve::register` adds. Every factory takes one options struct by value (`code_callouts(CodeCalloutsOptions::default())`, `smart_quotes(SmartQuotesOptions::default())`), so an option added later is a new field, not a new function. The options carry what the JSON form cannot, such as a build-time renderer for `static` mode (`build`), a highlighter or the `aria` mode of `code_group`. Without a build-time renderer, `static` mode writes the fallback code block (C2-X-052). Two matchers of one source name fail at registration (C2-X-014).

The host callbacks take one request struct. `Highlighter` and `UrlGenerator` return `Option<String>`, where `None` keeps the standard output; `DiagramBuilder` and `MathBuilder` return `Result<String, Error>`, where an error writes the fallback code block and reports `extension-renderer-failed` (C2-X-050).

```rust
use carve::api::extensions::{self, DiagramBuilder, MathBlockOptions, MathBuilder, PresetOptions};
use carve::api::{Carve, Error, Mode, RenderOptions};

let mut carve = Carve::new();
carve.register(extensions::math_block({
    let mut options = MathBlockOptions::default();
    options.build = Some(MathBuilder::new(|r| Ok(format!("<math>{}</math>", r.tex))));
    options
}))?;
carve.register(extensions::mermaid({
    let mut options = PresetOptions::default();
    options.build = Some(DiagramBuilder::new(|_| Err(Error::option("build", "no renderer"))));
    options
}))?;
let mut options = RenderOptions::default();
options.mode = Mode::Static;
let out = carve.render_with_diagnostics("```math\nx\n```\n\n```mermaid\nA\n```\n", &options)?;
assert!(out.html.starts_with(r#"<div class="math display" role="math"><math>x</math></div>"#));
assert!(out.html.ends_with(r#"<pre><code class="language-mermaid">A
</code></pre>"#));
assert_eq!(out.diagnostics[0].code, "extension-renderer-failed");
# Ok::<(), carve::api::Error>(())
```

```rust
use carve::api::{Carve, RenderOptions, extensions};

let mut carve = Carve::new();
carve.register(extensions::Bundle::merge([
    extensions::presets(extensions::PresetBuilders::default()),
    extensions::math_block(extensions::MathBlockOptions::default()),
]))?;
let html = carve.render("```math\nx^2\n```", &RenderOptions::default())?;
assert_eq!(html, r#"<div class="math display" role="math">\[x^2\]</div>"#);
# Ok::<(), carve::api::Error>(())
```

A host matcher claims a source form with its own code. `Matcher::new(extension, form, name, claimer)` names the form (`Form::Div`, `Fence`, `Inline` or `Leaf`) and the source name, and the claimer receives a `Claim`: the claimed core node typed as `api::ast::Node`, the `file` id it came from (`None` for the top file), the typed source record (`ClaimSource`, C2-X-024) and `source_name`, which names a div or fence in the claimed node's body, including one an expanded include holds. It returns `Claimed::Block` or `Claimed::Inline` with the name and version of the matcher's extension; the engine attaches `source`, `pos` and the remaining attributes, and checks the result (C2-X-031). `None` keeps the core node.

A claimer may keep the claimed node in the node it makes, as a child or in a slot: that node stays core, while the nodes in it are claimed as usual. An inline extension, a leaf extension or a code block that a claimer builds is claimed too. If that never ends, the claimed node stays core and the parse reports `extension-transform-failed` with the name of the extension; the limit is 32 claims, one in the result of the other. Results in results that together nest too deep fail in the same way.

```rust
use carve::api::ast::{BlockExtension, Node};
use carve::api::extensions::{Bundle, Claim, Claimed, Form, Matcher};
use carve::api::{Carve, Extension, ExtensionDeclaration, RenderOptions};

let claimer = |claim: &Claim<'_>| -> Option<Claimed> {
    let Node::Div(div) = claim.node else { return None };
    let mut ext = BlockExtension::default();
    ext.name = "ex.box".into();
    ext.version = "1".into();
    ext.fallback = div.children.clone();
    Some(Claimed::Block(ext))
};
let mut bundle = Bundle::default();
bundle.extensions.push(Extension::new(ExtensionDeclaration::new("ex.box", "1")));
bundle.matchers.push(Matcher::new("ex.box", Form::Div, "box", Box::new(claimer)));
let mut carve = Carve::new();
carve.register(bundle)?;
assert_eq!(carve.render("::: box
Hi
:::
", &RenderOptions::default())?, "<p>Hi</p>");
# Ok::<(), carve::api::Error>(())
```

The render options `soft_break` (`softBreak`: `newline`, `space` or `br`), `allow_losses` (`allowLosses`, the `DiagnosticCode`s of the render-loss channel left out of the record and of `strict_losses`) and `max_losses` (`maxLosses`, default 100; later losses are counted in `suppressed_diagnostics`) follow C2-H-203 to C2-H-205.

In `api::RenderOptions`, `symbols` maps symbol names to replacement text and defaults to an empty map. Set `xref_display` (default `false`) to honor the requested cross-reference display form in HTML (C2-H-096).

`heading_shift` (`headingShift`, a count from 0 to 5, flag `--heading-shift`) adds N to the level of every heading of the render, after includes and before the first registered transform, so extensions see the shifted levels and level options such as `TableOfContentsOptions` or `HeadingPermalinksOptions::levels` name them. A level above 6 is written as `<div role="heading" aria-level="N">` and reported once as `heading-shift-above-6`; under `roundtrip` each heading carries `data-carve-source-level`, which the HTML importer reads back. Ids, the tree and the formatter keep the authored levels (C2-H-208). The Markdown export reads it too and writes a level above 6 as 6 (`MarkdownExportOptions::heading_shift`); the plain-text and ANSI exports refuse it (C2-H-209). It replaces the 0.1 extension `heading_level_shift()`.

## Bindings and the JSON boundary

`api::json::call(&str) -> String` takes one JSON request and returns one JSON response. Bindings (carve-py with PyO3, carve-rb with magnus, carve-wasm with wasm-bindgen) can wrap this single function instead of mirroring every Rust type, and hosts that run the WASI build use it through `carve call`.

A request names the call with its `tooling.md` spelling:

```json
{"call": "renderWithDiagnostics", "source": "Hi *there*", "options": {"profile": "comment"}}
```

Fields: `source` (text) or `sourceBytes` (a list of byte values); `tree` (a tree as a JSON value) for the calls that read a tree and for `render` instead of a source; `json` (text) for `decodeTree`; `options`, keyed as in `data/options.json`; `positions` for `parse`; `target` for `write` (`carve`, `html`, `markdown`, `plain` or `ansi`; the three exports also read `smartTypography`, `strictLosses` and `urlPolicy`); `layout` for `write` to `carve`, the sidecar of `parseWithLayout`; `file` for `includeDependencies`, the id of the top-level document, which a tree in JSON does not carry (`Tree::set_file` in Rust). `from` for `importDocument` (`"html"`, `"markdown"`, `"gfm"`, `"djot"` or `"bbcode"`, with the input as `source`). A BBCode import refuses `rawHtml`, `labels`, `adapter` and `listTable` whenever they are given, a default value included (C2-T-076). `a` and `b` for `diffTree`; `tree`, `patch` and `fingerprint` for `applyPatch`; `text` for `headingId`; `offset` for `positionOf`. In JSON, `includes` is `{"root": DIR}` whose `DIR` is an absolute path, with optional `file`, `depth`, `bytes`, `count` and `allowAbsolute` (true by default); `extensions` and `renderers` accept the standard extensions only, since host code has no JSON form (C2-T-010). For the same reason `codeBlockRenderer` takes the harness function of the conformance cases, `{"syntax": "ts", "result": "<div>{default}</div>"}`: `result` replaces each block of that `syntax` (of any syntax without it), with `{default}` and `{syntax}` filled in, and `null` keeps the default HTML. `format` and `importDocument` answer with `source`, `write` with `output`.

A binding whose host supplies included files (a browser, an in-memory store) passes its resolver beside the request with `api::json::call_with_includes(&str, Includes)`. The resolver is the value of the `includes` option for that call; a request that also names `includes` in its options is refused. `format`, `formatWithDiagnostics` and `formatSourcePatch` refuse the resolver too. Call `parseWithDiagnostics` or `lint` with it to find a missing file.

The response is `{"ok": RESULT}` or an error with the row of C2-T-040:

```json
{"error": {"name": "CarveOptionError", "category": "usage", "status": 2, "message": "option nope: unknown option", "path": "/nope"}}
```

## Command line

`cargo install carve-lang` installs the `carve` command; with the `fs` feature the library runs the same command through `carve::run_command_line(arguments)`, which takes the arguments after the program name and returns the command's `ExitCode` without ending the process. A file argument of `-`, or none, reads standard input. `carve <command> --help` lists the flags of a command.

See the [shared command flags](https://github.com/markup-carve/carve/blob/main/spec/0.2/tooling.md#command-flags) for the full flag list.

| Command | Does |
|---|---|
| `carve render` (also with no command) | writes HTML, or with `--to markdown\|plain\|ansi` an export; `--from-ast` reads a JSON tree |
| `carve fmt` | writes canonical Carve source; `--check`, `--diff`, `--write` |
| `carve lint`, `carve fix` | the lint catalog; `fix` (or `lint --fix`) applies the fixes. `lint --llms` groups findings across files by rule, with counts, clauses, a fix hint and up to eight locations per rule |
| `carve diagnostics` | the parse diagnostics, and with `--includes` the include diagnostics; `--json` for JSON |
| `carve ast` | the tree as JSON; `--envelope`, `--positions` |
| `carve import --from html\|bbcode\|markdown\|gfm\|djot` | converts a document to Carve; `--directory` converts a Markdown folder. A loss source cannot spell is reported and the nearest source is written with status 0; the file fails only under `--strict-losses` (`render-loss`) or when the writer gave up on a block group (`writer-refused`, C2-T-034). A GFM table row with more cells than its header loses the excess cells and is reported as `import-structure-repaired` (C2-T-085); under `strict_losses` the library call returns `Error::Render` for it |
| `carve migrate-ast` | migrates stored 1.x or 2.x trees to 3.0 and preserves the envelope if present (C2-A-012, C2-T-036) |
| `carve flatten` | writes the source with includes expanded |
| `carve merge BASE OURS THEIRS` | three-way merge through `api::merge_tree`; canonical source, a JSON result with `--json`, or with `--keep-layout` OURS with the `create_source_patch` result applied, so its layout stays outside the changed blocks (one stderr line and canonical output when no safe patch exists) |
| `carve region [--code] NAME [file]` | prints the lines of an include region as JSON; a region the file does not open is `carve[include-unresolved]` with status 1 |
| `carve git diff`, `carve git merge` | the Git diff and merge drivers, see [the README](../README.md#semantic-git-diffs-and-merges-with-carve-rs) |
| `carve call` | one request of the JSON boundary on standard input (see below) |

`snippet-in-heading-id` warns when a snippet use contributes to a generated heading id. `carve fix` adds an id line above the heading and updates Carve links and cross-references when the new id is available and every reference can be rewritten.

The 0.1 rewrite command `carve upgrade` is part of carve-js, not of this crate.

## Standard extensions on the command line

`render`, `fmt`, `lint` and `ast` take `--extensions`, a JSON list of the standard extension names of `data/extensions.json`, and `--extension-options`, a JSON object of their renderer options keyed by extension name (C2-T-010). On `render` each listed extension renders with its standard renderer:

```sh
carve render --extensions '["carve.tabs","carve.fencedRender.mermaid"]' doc.crv
carve render --extensions '["carve.tabs"]' --extension-options '{"carve.tabs":{"mode":"aria"}}' doc.crv
carve render --smart-typography --extensions '["carve.smartQuotes"]' --extension-options '{"carve.smartQuotes":{"locale":"de"}}' doc.crv
```

The names include the 0.1 CLI keys: the diagram presets `carve.fencedRender.{abc,chart,d2,dot,graphviz,plantuml,puml,vega-lite,wavedrom}`, and the document extensions marked `transform` in the catalog, such as `carve.headingPermalinks`, `carve.toc` and `carve.smartQuotes` (C2-X-071 to C2-X-075). `carve.glossary` brings `carve.term` with it and `carve.index` brings `carve.indexTerm`.

A name that is not a standard extension, an option the extension's renderer does not declare, or options for an extension that `--extensions` does not list are usage errors. Host extensions and renderers take Rust code and stay library-only. `carve <command> --help` lists the flags of a command.

`render --quote-locale LOCALE` registers `smartQuotes` with that locale, so `--quote-locale de` writes `„a“` (the 0.1 flag, kept as an engine flag under C2-T-003). The locale falls back to its language, then to English. It applies to HTML output; with any other `--to` it is a usage error.

## WASI command

`carve` builds for `wasm32-wasip1`:

```sh
cargo build --release --target wasm32-wasip1 --bin carve
echo '{"call":"render","source":"Hi"}' | wasmtime target/wasm32-wasip1/release/carve.wasm call
```

`carve call` reads one request on standard input, writes the response and a line feed on standard output, and exits with the status of the error, or 0. carve-go and hugo-carve can run it under any WASI runtime. CI runs the build under Node's WASI runtime (`tools/wasi-smoke.mjs`).

The WASI build reads tree JSON up to 1,350 levels deep; the `wasm32-unknown-unknown` build for browsers stops at 1,000. `decodeTree` refuses a deeper JSON text with a `CarveTreeError` of reason `too-deep`. A tree inside the request, as in `render` or `migrateTree`, counts toward the nesting of the request, which may be three levels deeper; past that the call returns a `CarveOptionError` for the option `request`. The WASI bound is sized for the stack that carve-go gives. Wasmtime allows 512 KiB by default, which is not enough for every operation on trees that deep. Give it 2 MiB:

```sh
wasmtime run -W max-wasm-stack=2097152 target/wasm32-wasip1/release/carve.wasm call
```

## Migrating from 0.1

The 0.1 engine is gone from this crate; the 0.2 `carve` command replaces the 0.1 one. The table maps only the 0.1 calls that the bindings (carve-py, carve-rb, carve-wasm) use today, not the whole 0.1 crate root. [the migration guide](https://github.com/markup-carve/carve-rs/blob/main/docs/migrating-from-0.1.md) maps the remaining 0.1.15 root items, among them those that kept their names under `carve::api`, and the 0.1 command-line flags that [`spec/0.2/UPGRADING.md`](https://github.com/markup-carve/carve/blob/main/spec/0.2/UPGRADING.md) does not name. `carve::profile` names a different module in 0.2: the 0.1 profile filter is now `RenderOptions::profile`, and `carve::profile` holds the stage-timing hooks behind the `unstable-profile` Cargo feature, off by default and outside semver. `gone` means 0.2 has no counterpart.

| 0.1 call | 0.2 call |
|---|---|
| `parse`, `parse_with_options` | `api::parse` |
| `prepare_document_for_render` | `api::parse`: the tree it returns is resolved |
| `to_html`, `to_html_with_options`, `try_to_html_with_options` | `api::render` |
| `render_html`, `render_html_with_options` | `api::render_tree` |
| `to_html_with_report`, `with_render_loss_report` | `api::render_with_diagnostics` |
| `apply_profile_with_typography` | `RenderOptions::profile` and `RenderOptions::smart_typography` on `api::render` |
| `to_json`, `try_to_json_with_options` | `api::parse` then `api::encode_tree` |
| `from_json` | `api::decode_tree` accepts 3.0 trees. Run `carve migrate-ast` first for 1.x or 2.x input |
| `expand_includes` | `ParseOptions::includes` on `api::parse`, `RenderOptions::includes` on `api::render` |
| `select_include_region` | `api::include_region(text, name, &RegionOptions)` (field `code` for `@code` markers) returns an `api::Region` (`text`, `start`, `end`) or an `api::RegionError`; `carve region [--code] NAME [file]` prints the lines as JSON |
| `lint_carve`, `lint_carve_with_options` | `api::lint` |
| `lint_accessibility` | `api::lint`: `a11y/image-alt` and `heading-level-skip` are catalog rules |
| `extensions::registry::by_key`, `extensions::registry::keys` | `Carve::enable_standard` with a `StandardExtension`, which parses from a qualified name such as `carve.codeGroup` (0.1 `code-group`). `keys` is gone: 0.2 has no call that lists the names. Host extensions go to `Carve::register_extension` |
| `to_carve`, `render_carve`, `try_to_carve_with_options`, `to_carve_with_report` | `Carve::format`, `Carve::write` |
| `to_markdown`, `render_markdown`, `render_markdown_with_options`, `try_to_markdown_with_options`, `to_markdown_with_report` | `export::to_markdown`, writer target `markdown` |
| `to_plain_text`, `render_plain_text`, `render_plain_text_with_options`, `try_to_plain_text_with_options`, `to_plain_text_with_report` | `export::to_plain_text`, writer target `plain` |
| `to_ansi`, `render_ansi`, `render_ansi_with_options`, `try_to_ansi_with_options`, `to_ansi_with_report` | `export::to_ansi`, writer target `ansi` |
| `html_to_ast`, `migrate_html` | `api::import_document` |
| `parse_with_source_layout` | `api::parse_with_layout` |
| `djot_to_carve`, `migrate_djot`, `try_migrate_markdown`, `try_markdown_to_ast` | `api::import_document` with `DjotImportOptions::default()`, `MarkdownImportOptions::default()` or `GfmImportOptions::default()` |
| `try_migrate_markdown_for_directory`, `try_migrate_markdown_for_directory_with_destinations` | gone: the directory run is `carve import --from gfm --directory`; for one document call `api::import_document` with `GfmImportOptions::default()` |
| `bbcode_to_carve`, `migrate_bbcode` | `api::import_document` with `ImportFormat::Bbcode` returns the typed tree, source and losses; the source-only adapter is not restored (C2-T-076 to C2-T-079) |
| `create_ast_patch`, `apply_ast_patch`, `ast_patch_to_json`, `ast_patch_from_json` | `api::diff_tree`, `api::apply_patch` (C2-T-043, C2-T-044): patches are JSON values in the 0.2 form, so a 0.1 patch is not read |
| `create_reversible_ast_patch`, `apply_reversible_ast_patch` | `api::create_reversible_tree_patch`, `api::apply_reversible_tree_patch`: a new version 2 patch; 0.1 FNV patches are not accepted |
| `merge_ast`, `merge_ast_with_resolver` | `api::merge_tree` returns a typed `MergeResult`; inspect conflicts and supply an edited tree for a second call instead of passing a resolver callback |
| `parse_snapshot`, `parse_snapshot_with_prior_tree`, `reparse` | same names in `api::incremental`, behind the `unstable-incremental` feature: the snapshots hold 0.2 trees |
| `parse_snapshot_with_identity` | gone: node identity is the core `id` of AST 3.0, carried by `parse_snapshot_with_prior_tree` |
| `try_render_html_streaming`, `StreamOutcome` | gone: 0.2.0 defines no streaming renderer. Use `api::render`; for appended input use `api::StreamingSession` (C2-T-056) |
| `to_prosemirror`, `from_prosemirror`, `from_prosemirror_with_report` | `api::prosemirror` (the kit's 0.2 schema; see the ProseMirror section) |
| `decision_trace` | gone: a 0.1 debugging aid |
| `parse_locator`, `ParsedLocator` | gone: 0.1 split the text after the comma in a citation into a CSL label and value. In 0.2 the locator is the `locator` attribute, `:cite[doe]{locator="p. 4"}` (C2-X-058), and the citations renderer writes it as given |
| `stamp_carve`, `read_stamp`, `needs_review` | gone: version stamps belong to the 0.1 upgrade flow; the rewrite tool is part of carve-js |
| `sanitize_svg` | `api::extensions::sanitize_svg`; `SanitizeSvgOptions` gains `url_policy` and is no longer `Copy` |

Option types: `carve::Options::new()` and `Options::default()` become `api::ParseOptions::default()` for a parse and `api::RenderOptions::default()` for a render. `Profile`, `Mode` and the heading-id setting (`AsciiHeadingIds` in 0.1, `HeadingIds` in 0.2) keep their roles. `IncludeOptions`, `IncludeContext` and `IncludeResolved` become `api::Includes` with an `api::Resolver`.

## Spec gaps and engine choices

- `tooling.md` gives `includeDependencies` a tree. `api::include_dependencies` reads the include nodes of an expanded tree; the `from` of a top-level include is the `file` id given in `Includes`, or set with `Tree::set_file` on a decoded tree.
- On bytes with malformed UTF-8, `parse_with_diagnostics`, `render_with_diagnostics` and `lint` read the replaced text and move each range back to input byte offsets; a range edge inside a replaced sequence moves to the end of that sequence.
- `parseWithLayout` returns a version 2 source-layout record beside the tree. `migrateTree` returns a layout record containing known spelling facts from the old tree, or a measured record when `source` is supplied. `Carve::write` and `write_with_diagnostics` read a supplied record with the tree before they write and refuse a malformed one with `Error::Layout` (C2-W-001, C2-L-058); a fact on an entry whose node does not define it is ignored.

`SourceLayout` (the carve-js name) is the version-2 layout record, and `JsonPatch` is an RFC 6902 operation list over the encoded tree. Both hide their representation: read them with `as_value`, `into_value` or `to_json`, and build them with `SourceLayout::from_json`, `SourceLayout::from(Value)`, `JsonPatch::from_value`, `JsonPatch::from_json` or `JsonPatch::from(Vec<PatchOperation>)`. The `Add`, `Replace`, and `Test` variants hold arbitrary values in `JsonPayload`. Serde reads and writes both records as their JSON form. Building a `SourceLayout` checks only that it is JSON; the writer reads the record against its tree, and `SourceSnapshot::from_parts` reads it without one. `ReversibleTreePatch::forward` and `inverse` are `JsonPatch` values; their wire form is unchanged.
- `migrateTree` reads a 1.x `keyValues` object without `order` in sorted member order: the JSON reader of this crate does not keep member order.
- Markdown, GFM and Djot import (carve-js#5074) render HTML with comrak (the cmark-gfm port) and jotdown (vendored in `src/jotdown` with a linear opener lookup) and read it with the HTML importer, raw HTML kept. Markdown and GFM import read a container directive with a name, such as `:::note`, as a native block: its `[label]` becomes the title and its `{...}` the attributes. `::leaf` and `:text` directives import as text. Djot import reads `:::` lines as Djot divs.
- `tree_fingerprint` hashes this engine's `encode_tree`. Member order is not fixed across engines (carve#6099), so a fingerprint from another engine does not match the same tree here.
- Extension host: resolution visits the children and slots of an extension node when a renderer is registered for it in the channel of the render and the profile admits the node, and its fallback otherwise (C2-X-032). `RenderContext::blocks` and `RenderContext::inlines` render a slot as part of the whole document, with its references, notes and ids: a tab panel resolves a link definition that stands after the tabs. The claim ownership of C2-X-054 is not tracked.
- Include resolver on WASI preview 1 and Windows: Rust has no stable identity of an open file there, so the resolver checks after the open that the target still canonicalizes to itself inside the root and has the type, length and modification time of the opened file.
- The social option's host functions (`resolveMention`, `resolveTag`, `context`, C2-H-126) are `RenderOptions::social_resolvers`, a `SocialResolvers` beside the `Social` templates. A resolver gets a `SocialRequest { kind, name, context }` and returns `Option<String>`; `context` is a `serde_json::Value`. They have no JSON form.

## Typed AST fields in 0.2.1

`api::ast` exposes typed metadata, direction, document declarations, resources, stages, include options and citation locators. `Metadata` holds `Children` for inline and block slots; custom metadata fields use the recursive `MetadataValue` enum. `Dir` and `Stage` are closed enums. `Document::extensions` uses `api::ExtensionDeclaration`. The JSON boundary remains `api::decode_tree` and `api::encode_tree`; these calls retain the existing AST JSON form.

HTML import accepts `HtmlImportOptions::alignment_classes` (JSON `alignmentClasses`) as an opt-in map from `left`, `center`, and `right` to class names containing ASCII letters, digits, `_`, or `-`. For example, `alignmentClasses: { right: "align-right" }` imports `<p style="text-align:right">x</p>` as `{.align-right}` followed by `x`. The empty default preserves the `style` attribute. Mapping uses the effective `text-align` declaration, including `!important` precedence, or the `align` attribute when no CSS alignment exists. Other style declarations and existing classes remain; table-cell structural alignment is unchanged (C2-M-121).
