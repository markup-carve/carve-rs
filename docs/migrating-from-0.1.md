# Migrating from carve-lang 0.1.15

## Diagnostic record fields in 0.2.x

The public Rust fields `Entry::code`, `Entry::severity`, `Entry::channel`, `Assessment::fidelity`, and `Assessment::confidence` now hold `RecordCode`, `Severity`, `DiagnosticChannel`, `Fidelity`, and `Confidence` enums. Code that reads those fields as `String` must use `.as_str()` or match the enum. Constructors still accept string values; `Other(String)` keeps host-defined spellings. The JSON record keeps exactly the same string fields and values. This intentional Rust API change follows the maintainer's ruling on carve-rs#5472.

This page lists the public API of the last 0.1 release, carve-lang 0.1.15, that the [migration table of the engine reference](rust-engine-reference.md#migrating-from-01) does not name, and what a 0.1 user moves to. That table covers the calls the bindings use; this page covers the rest of the 0.1 crate root. [Results that change in 0.2](#results-that-change-in-02) lists the 0.1.14 outputs that 0.2 changes on purpose. The full 0.1.15 reference stays on [docs.rs](https://docs.rs/carve-lang/0.1.15/carve/). The output comparisons below use 0.1.14 as their measured baseline.

Read the CHANGELOG's mentions of the `carve2` crate as release history: `carve2` never shipped. A 0.1 user moves from carve-lang 0.1.15 straight to carve-lang 0.2, whose library is `carve::api`.

## Same name under `carve::api`

These 0.1 root items moved under `carve::api`. They keep their names, except where the row gives another:

| 0.1 item | 0.2 path |
|---|---|
| `AutolinkOptions`, `CrossrefStyle`, `ExternalLinksOptions`, `HeadingNumbersOptions`, `HeadingReferenceOptions`, `ListType` | `api::extensions` |
| `CitationMode` | `api::extensions`, read by `CitationsOptions` |
| `CodeGroupOptions` | `api::extensions` |
| `ContentMode`, `FencedRenderOptions` | `api::extensions` |
| `QuoteCharacters`, `SMART_QUOTE_LOCALES` | `api::extensions::QuoteGlyphs::for_locale` and `smart_quote_locales` (0.2.1) |
| `SanitizeResult` | `api::extensions`, returned by `sanitize_svg` |
| `SwatchPosition`, `SwatchShape` | `api::extensions` |
| `UrlGenerator`, `WikilinksOptions` | `api::extensions`; `UrlGenerator` takes a `WikilinkRequest` in 0.2.1 |
| `ProseMirrorImport` | `api::prosemirror` |

Each options type now goes to a factory in `api::extensions` (`autolink`, `external_links`, `heading_numbers`, `fenced_render`, `wikilinks` and the rest), which returns a `Bundle` for `Carve::register`.

## Public Rust construction and moved paths

The 0.2 public AST nodes, options, records, and extension declarations are non-exhaustive. Create an option with `Default` and assign its public fields, for example `let mut opts = api::RenderOptions::default(); opts.heading_shift = 1;`. Owned nodes use `Default`; `api::Entry::new`, `api::ByteRange::new`, and `api::ExtensionDeclaration::new` create records that callers must supply. Match public enums with a wildcard arm. Typed AST field enums are re-exported under `api::ast`, for example `api::ast::XrefDisplay`.

`parse_snapshot` now returns `Result<IncrementalParse, api::Error>`, and its module path `carve::incremental::parse_snapshot` moved to `api::incremental`, behind the `unstable-incremental` feature (see [Incremental parse](#incremental-parse-in-the-02-patch-series)). The old root `carve::SPEC_VERSION` string is now `api::SPEC_VERSION.version`; `api::SPEC_VERSION.commit` names the pinned spec commit.

## `Document::summary`

`Document::summary()` is `api::Tree::summary()`. It returns `api::TreeSummary`, four counts that format with bounded output however deep the tree is, and it does not walk descendants:

| 0.1 `DocumentSummary` | 0.2 `TreeSummary` |
|---|---|
| `root_blocks` | `root_blocks`: every direct child of the document |
| `footnote_definitions` | `footnote_definitions`: direct `footnote` children |
| `frontmatter_entries` | `frontmatter_blocks`: direct `frontmatter` children. 0.2 frontmatter is not parsed into entries |
| `source_bytes` | `source_bytes`: the tree's `srcByteLength`, the input's UTF-8 length after `api::parse`, zero for a decoded tree without it |

## `carve::profile` is a different module

In 0.1, `carve::profile` was the profile filter: the `Profile` type and the link policy that ran before rendering. In 0.2, `carve::profile` is the stage-timing hook module of the `bench/` timing program. It exists only with the `unstable-profile` Cargo feature, which is off by default and outside semver, and it is no host API. The profile is now the `RenderOptions::profile` field (`api::Profile`), and the link policy is the `api::extensions::link_policy` factory.

## Rust API changes in 0.2.x (carve-rs#5474)

Tree decoding, validation, and patching now accept one set of host extension declarations. A custom required extension must match the registered name, version, and slot order. Use the existing `TreeReadOptions` on decode and validate, and `PatchOptions::read` on patch. A call without custom extensions can still use the default reader.

```rust
// Before: a custom required extension was refused by the reader.
let tree = api::decode_tree(&json)?;
let patched = api::apply_patch(&tree, &patch, None)?;

// After: register the same declarations for each read boundary.
let mut read = api::TreeReadOptions::default();
read.extensions = &declarations;
let tree = api::decode_tree(&json, &read)?;
api::validate_tree(&tree, &read)?;
let mut patch_options = api::PatchOptions::default();
patch_options.read = read;
let patched = api::apply_patch(&tree, &patch, &patch_options)?;
```

`migrate_tree` now returns the full `MigrationResult` and takes `MigrateOptions`. For an input envelope, `envelope` is present; diagnostics and layout remain available.

```rust
// Before
let tree = api::migrate_tree(&old)?;
let full = api::migrate_tree_with(&old, &MigrateOptions::default())?;

// After
let full = api::migrate_tree(&old_json, &MigrateOptions::default())?;
let tree = &full.tree;
```

`parse` now accepts `ParseOptions::positions = false` when the returned tree should omit source positions. It defaults to `true`.

```rust
let mut options = api::ParseOptions::default();
options.positions = false;
let tree = api::parse("Hello", &options)?;
assert!(!api::encode_tree(&tree).contains("\"pos\""));
```

Import losses and budgets live in `HtmlImportOptions.common` and the HTML budget fields. Other formats have their own option structs; see [UPGRADING.md](../UPGRADING.md#import-and-export-target-options). The `import_document_with`, `import_document_with_node_budget` and `import_document_with_budget` methods are removed.

```rust
// Before
let imported = host.import_document_with_budget(html, &options, &losses, budget)?;

// After
let mut options = HtmlImportOptions::default();
options.common.allow_losses = vec![DiagnosticCode::ImportElementDropped];
options.common.max_losses = 10;
options.max_nodes = Some(1_000);
options.max_depth = Some(32);
let imported = host.import_document(html, &options)?;
```

## Layout records and tree patches in the 0.2 patch series

The source-layout record and the tree JSON Patch were `serde_json::Value` in the public API. They are now the types `api::SourceLayout` and `api::JsonPatch` (carve-rs#5624):

- `LayoutResult::layout`, `MigrationResult::layout` and `WriteOptions::layout` hold a `SourceLayout` (`Option<SourceLayout>` in `WriteOptions`).
- `IncrementalParse::source_layout_json: String` is now `IncrementalParse::layout: SourceLayout` (behind `unstable-incremental`, see [Incremental parse](#incremental-parse-in-the-02-patch-series)); call `to_json()` for the old text.
- `api::validate_layout` was removed. Build `SourceLayout::from(record)` and pass the record to the writer, which checks it against the tree.
- `api::diff_tree` returns `Result<JsonPatch, Error>`. A tree that could not be encoded used to give an empty patch, which reads as "equal trees"; it is now `Error::Patch`.
- `api::apply_patch` takes `&JsonPatch`, and `ReversibleTreePatch::forward` and `inverse` are `JsonPatch`. Their JSON form does not change.

```rust
// Before
let nodes = &parsed.layout["nodes"];
api::validate_layout(&record)?;
options.layout = Some(record);
let patch = api::diff_tree(&a, &b);
let tree = api::apply_patch(&a, &[json!({"op": "remove", "path": "/children/0"})], None)?;

// After
let nodes = &parsed.layout.as_value()["nodes"];
options.layout = Some(api::SourceLayout::from(record));
let patch = api::diff_tree(&a, &b)?;
let ops = api::JsonPatch::from(vec![api::PatchOperation::Remove {
    path: "/children/0".into(),
}]);
let tree = api::apply_patch(&a, &ops, &api::PatchOptions::default())?;
```

## The writer reads the layout sidecar (carve#7849)

`write` and `writeWithDiagnostics` now read a supplied `WriteOptions::layout` with the tree before they write (C2-W-001, C2-L-058). A malformed record is refused with `Error::Layout` and its `path` and `reason`; nothing is written.

- `api::validate_layout` is removed. C2-T-005 lists no such call; pass the record to the writer, which checks it against the tree.
- Building a `SourceLayout` (`from_json`, deserialization, `SourceLayout::from(Value)`) checks only that the value is JSON. `TryFrom<Value>` is now `From<Value>`.
- A fact on an entry whose node type does not define it (`wraps` on a paragraph, `openerRaw` on an entry that names no node) is ignored instead of refused.

```rust
// Before
options.layout = Some(api::validate_layout(record)?);
let text = carve.write(&tree, &options)?;

// After
options.layout = Some(api::SourceLayout::from(record));
let text = carve.write(&tree, &options)?; // Error::Layout for a malformed record
```

## Incremental parse in the 0.2 patch series

No clause of the 0.2 tooling table specifies an incremental parse, so 0.2.1 moves it out of the stable API (carve-rs#5630):

- `api::incremental` needs the `unstable-incremental` feature, and any release may change it. The `api` root no longer re-exports its items: import `carve::api::incremental::{parse_snapshot, reparse, TextChange}`.
- `reparse` borrows the snapshot, `reparse(&parsed.snapshot, &changes)`, so a refused change list leaves it usable.
- Errors are `api::Error`. A change list the snapshot cannot take is `Error::Option` with `option == "changes"` and the message `text change is out of bounds`, `text change splits a UTF-8 code point` or `text changes overlap`. `IncrementalParseError` and `InvalidTextChange` are gone.
- The parsed tree is `IncrementalParse::tree()` (and `ParserSnapshot::tree()`), not a field.
- The node identity sidecar is gone: `NodeIdentity`, `NodeIdentityEntry`, `parse_snapshot_with_identity` and `IncrementalParse::node_identity`. Node identity is the core `id` of AST 3.0 (C2-A-224 to C2-A-228): give `parse_snapshot_with_prior_tree` a tree with `id` fields, and `reparse` carries them to uniquely matched nodes.

```rust
// Before: let next = api::reparse(first.snapshot, &changes)?; use(next.tree);
// After:  let next = api::incremental::reparse(&first.snapshot, &changes)?; use(next.tree());
```

## Typed errors in 0.2.1

`api::Error` now carries exactly the fields and reason codes of the spec error table (`data/errors.json`, C2-T-080, carve#7850), the same fields carve-js and carve-php expose. This is the last breaking change to the error types; later versions only add variants, fields and codes, so match with `..` and a `_` arm.

- Every struct variant is `#[non_exhaustive]`: match with `{ field, .. }`. Hosts build an error with `Error::option(name, message)` or `Error::option_with(name, reason, message)`.
- A `reason` is a typed enum whose `as_str()` is the spec code: `TreeErrorReason`, `LayoutErrorReason`, `MergeErrorReason`, `OptionErrorReason`, `PatchErrorReason`, `ReversiblePatchReason`, `SourcePatchErrorReason`, `ImportInputReason`. Prose moved to `message` and the `Display` text. Each enum compares equal to its code string (`reason == "stale-tree"`).
- `Error::category()` returns `ErrorCategory` instead of `&str`; `as_str()` gives the old string. `Error::status()` is gone: use `error.category().status()`.
- `Error::path()` returns `Option<&str>`. `Error::reason()` returns the code of any error that has one. `Error::import_limit()` is gone.
- `Error` derives `Debug`, `Clone` and `PartialEq`, no longer `Eq`.

| 0.2.0 | 0.2.1 |
|---|---|
| `Option { option, message }` | `Option { option, path, reason, message }`; `reason` is `unread-option` for an option the call does not read, `unknown-option`, `unsupported-option` or `invalid-value`; a nested value points below the option (`/urlPolicy/deny`) |
| `Input { profile: String, limit }` | `Input { profile: Profile, limit }` |
| `Render { codes: Vec<String> }` | `Render { diagnostics: Vec<Entry> }`, the loss entries with their paths and ranges |
| `Tree(TreeError)`, `TreeError::{Json, Schema, Reader, Decode}` | `Tree(TreeError)`, one struct `TreeError { path, reason, message }` |
| `Layout { path, reason: String }` | `Layout { path, reason: LayoutErrorReason, message }` |
| `ImportInput { message }` | `ImportInput { from: ImportFormat, reason: ImportInputReason, message }` |
| `ImportLimit`, `ImportDepthLimit` | `ImportLimit { from, option: ImportLimitOption, limit }`, `limit` the budget value |
| `Patch`, `ReversiblePatch`, `SourcePatch` `{ path, reason: String }` | `{ path, reason: <typed>, message }` |
| `Merge { reason: String }` | `Merge { reason: MergeErrorReason, message }` |
| `Export { diagnostics }`, `ExportCapped { diagnostics, suppressed_diagnostics }` | one `Export { diagnostics, suppressed_diagnostics }` |
| `Unsupported { call }` | gone. `format` on a host without a carve writer is `Write` |

`createReversibleTreePatch` no longer reports `invalid-tree` or `patch-invariant`: a tree without a JSON form is `CarveTreeError`, a failed verification `result-fingerprint-mismatch`. `applySourcePatch` reports two insertions at one offset as `ambiguous-insertion` and checks bounds before order, as carve-js does.

The JSON boundary (`api::json::call`) writes the same fields beside `name`, `category`, `status` and `message`: `reason` is the code (it was prose), and `ImportLimitError` carries `from`, `option` and the integer `limit` (it was `"nodes"` or `"depth"`).

```rust
// Before
Err(Error::ImportDepthLimit) => ...
Err(Error::Patch { reason, .. }) if reason.starts_with("index") => ...
// After
Err(Error::ImportLimit { option: ImportLimitOption::MaxDepth, limit, .. }) => ...
Err(Error::Patch { reason: PatchErrorReason::MissingMember, .. }) => ...
```

## Typed option values and host callbacks in 0.2.1

Four option fields that held a closed set as strings are typed in 0.2.1 (carve-rs#5633). The JSON boundary and the command line read the same strings as before.

| 0.2.0 | 0.2.1 |
|---|---|
| `LintOptions::rules: HashMap<String, String>` | `HashMap<String, RuleSetting>`, `RuleSetting::On` or `RuleSetting::Off` |
| `LintOptions::platforms: Vec<String>` | `Vec<Platform>`, `Platform::Github` |
| `Options::allow_losses`, `ImportOptions::allow_losses: Vec<String>` | `RenderOptions::allow_losses`, `CommonImportOptions::allow_losses: Vec<DiagnosticCode>`; a code outside the render-loss channel is still refused |
| `Options::allows(&str)` | `RenderOptions::allows(DiagnosticCode)` |
| `CodeBlockRenderer::new(\|node, default_html\| ..)` | `CodeBlockRenderer::new(\|request\| ..)` with `request.node`, the owned `&api::ast::CodeBlock`, and `request.default_html` |
| `CodeBlockRenderer.0`, `SocialResolver.0` | private; build both with `new` |

`RuleSetting` and `Platform` parse from a string (`"off".parse::<RuleSetting>()?`), `DiagnosticCode` has `from_catalog`, and all three have `as_str` for the option value. `CodeBlockRequest`, like `SocialRequest`, is `#[non_exhaustive]`, so a later field is no break.

```rust
// Before
lint.rules.insert("bare-html-tag".into(), "off".into());
lint.platforms.push("github".into());
options.allow_losses = vec!["destination-denied".into()];
options.code_block_renderer = Some(CodeBlockRenderer::new(|node, default_html| {
    (node.syntax == Some("ts")).then(|| format!("<div>{default_html}</div>"))
}));
// After
lint.rules.insert("bare-html-tag".into(), RuleSetting::Off);
lint.platforms.push(Platform::Github);
options.allow_losses = vec![DiagnosticCode::DestinationDenied];
options.code_block_renderer = Some(CodeBlockRenderer::new(|request| {
    (request.node.syntax.as_deref() == Some("ts")).then(|| format!("<div>{}</div>", request.default_html))
}));
```

## Owned AST in 0.2.1 (carve-rs#5632)

The owned node types under `api::ast` are a plain Rust model of the tree. Their JSON form is the one `api::decode_tree` reads and `api::encode_tree` writes.

| 0.2.0 | 0.2.1 |
|---|---|
| `serde_json::to_string(tree.document())`, `serde_json::to_value(&node)` | `api::encode_tree(&tree)` (or `encode_tree_with` to drop positions); the owned nodes, `Children`, `Attrs`, `Marker` and `Task` no longer implement `Serialize` |
| `serde_json::from_str::<Document>(json)`, `serde_json::from_value::<Node>(v)` | `api::decode_tree(json, &TreeReadOptions::default())?.document()`; the owned types no longer implement `Deserialize`, which skipped the reader checks (C2-A-188) |
| `api::ast::Pos` (`Copy`, no `file`) | `api::ast::Pos` with `file: Option<Str>`, the included file of the node (C2-A-142); it is `Clone`, not `Copy`, so read it by reference (`node.pos.as_ref()`) or clone it |
| `api::ast::dedupe_keys`, `dedupe_keys_semantic`, `merge_keys_ordered` | removed from the public API; `Attrs::merge` and `Attrs::get` stay |
| `in_arena(&Arena)` on owned nodes, `Attrs`, `Marker`, `Task` | removed from the public API; its argument type was never public |
| `BlockExtension` and `InlineExtension` `slots: Option<serde_json::Value>` | `slots: Option<ExtensionSlots>`: named node lists sorted by name, read with `ext.slot("body")` (`Option<&Children>`), `get`, `iter` and `names`, set with `insert` and `remove`; a renderer receives the same owned node, so `cx.blocks(body)` renders a slot without a decode |
| `source: Option<serde_json::Value>` on extension nodes | `source: Option<ExtensionSource>` with `form: ExtensionForm`, `name`, `body`, `title`, `group_label`; `extensions::Form` is the same enum and `extensions::ClaimSource` its borrowed form |
| `payload: Option<serde_json::Value>` on extension nodes | `payload: Option<Vec<ExtensionPayload>>`, each entry a `format` and its `value` (still JSON: a payload value is free data) |
| `props: Option<serde_json::Value>` on extension nodes | `props: Option<serde_json::Map<String, Value>>`: the object itself, since prop values are free JSON |

```rust
// Before
let json = serde_json::to_string(tree.document())?;
let doc: carve::api::Document = serde_json::from_str(&json)?;
let start = doc.children[0].pos().map(|p| p.start_offset);

// After
let json = api::encode_tree(&tree);
let again = api::decode_tree(&json, &api::TreeReadOptions::default())?;
let start = again.document().children[0].pos().map(|p| p.start_offset);
let file = again.document().children[0].pos().and_then(|p| p.file.as_deref());
```

```rust
// Before: a renderer decoded its slot from JSON
let body: Vec<api::ast::Node> = ext
    .slots
    .and_then(|slots| slots.get("body"))
    .map(|v| serde_json::from_value(v.clone()))
    .transpose()?
    .unwrap_or_default();
Ok(cx.blocks(body.as_slice()))

// After: the slot is a typed node list
Ok(ext.slot("body").map_or_else(|| Output::text(""), |body| cx.blocks(body)))
```

## Removed root items by area

`gone` means 0.2 has no counterpart.

| 0.1 items | 0.2 |
|---|---|
| `ast_json`, `try_to_json`, `to_json_with_options`, `AstJsonError`, `AstJsonErrorKind`, `AST_CONTRACT_VERSION`, `CORE_AST_VOCABULARY`, `RawNodeType` | `api::encode_tree`, `api::encode_tree_with`, `api::decode_tree` and `api::validate_tree` read and write 3.0 trees; `api::NODE_TYPES` lists the node types. Errors are `api::Error` |
| `ast_envelope`, `to_ast_envelope_json`, `from_ast_envelope_json`, `AstEnvelopeError`, `AstEnvelopeExtension`, `AstEnvelopeOptions`, `AstEnvelopeReaderOptions` | `api::encode_envelope` writes an envelope; `api::decode_tree` with `TreeReadOptions` reads one |
| `ast_sidecars`, `AstSidecarError`, `AnnotationAnchor`, `AnnotationRange`, `AnnotationRanges`, `to_annotation_ranges_json`, `from_annotation_ranges_json`, `to_source_layout_json` | gone as JSON sidecars. Tree nodes carry their source positions (`api::encode_tree_with` writes them), `api::position_of` turns a byte offset of the source into a line and column, and `api::parse_with_layout` returns the source-layout record |
| `NodeProvenance`, `Provenance`, `ProvenanceOrigin`, `ProvenanceSource`, `authored_provenance`, `parse_with_authored_provenance`, `to_provenance_json`, `from_provenance_json` | gone |
| `fresh_node_identity`, `to_node_identity_json`, `from_node_identity_json`, `NodeIdentityEntry` | gone: node identity is the core `id` field of AST 3.0, carried by `api::incremental::parse_snapshot_with_prior_tree` and `reparse` |
| `ast_patch`, `AstPatchError`, `AstPatchOperation` | `api::diff_tree` and `api::apply_patch` with 0.2 patches |
| `ReversibleAstPatch` | gone: 0.2 has no reversible patch |
| Table preservation reports | `api::assess_table_preservation` checks a typed 3.0 tree for HTML, Markdown, plain text, or ANSI output; `api::render_with_table_preservation` returns the target output and its independent bounded report. The report remains incomplete even when it has no findings. |
| `SourcePatch`, `SourcePatchError`, `SourceEdit`, `SourceEditKind`, `SourceSuggestion`, `SourceUnspellable`, `create_source_patch`, `apply_source_patch`, `to_carve_patch` | `api::SourceSnapshot::parse`, `api::create_source_patch`, `api::apply_source_patch` and `api::format_source_patch`. Version 2 patches use SHA-256 and a parsed source snapshot; recreate version 1 patches from their source |
| `ast_merge`, `MergeConflict`, `MergeConflictReason`, `MergeResolution`, `MergeResult` | `api::merge_tree` and typed `MergeResult` / `MergeConflict`; a resolver callback is not part of the 0.2 contract |
| `render_html_owned`, `render_html_owned_with_options`, `to_html_with_options_and_report`, `RenderResult`, `RenderLoss`, `RenderLossError`, `RenderDepthError`, `CheckedRenderOptions`, `DEFAULT_MAX_RENDER_LOSSES`, `MAX_RENDER_DEPTH`, `expands_for_target` | `api::render_tree`, or `api::render_tree_with_diagnostics` for the losses (`RenderResult { html, diagnostics, suppressed_diagnostics }`). `RenderOptions::max_losses`, `allow_losses` and `strict_losses` replace the loss settings |
| `RenderTarget`, `render_carve_with_options`, `to_carve_with_options`, `CarveWriterOptions`, `RenderCarveError`, `to_markdown_with_options`, `MarkdownRenderError`, `to_plain_text_with_options`, `to_ansi_with_options` | `Carve::write` with `WriteOptions`, or a writer from `Writers`; the targets are `carve`, `html`, `markdown`, `plain` and `ansi`. The exports also live in `carve::export` |
| `SmartTypographyMode` | `RenderOptions::smart_typography` |
| `label_default`, `LABEL_FOOTNOTE_BACKLINK` | `RenderOptions::labels` |
| `apply_profile`, `profile_filter`, `ProfileFilterResult`, `ProfileViolation`, `ProfileViolationError`, `DisallowedAction` | `ParseOptions::profile` on `api::parse` and `RenderOptions::profile` on `api::render`. 0.2 has no standalone filter call |
| `LinkPolicy` | `api::extensions::link_policy(LinkPolicyOptions)` |
| `prepare_doc_with_includes`, `PreparedWithIncludes`, `IncludeResult` | `ParseOptions::includes` on `api::parse`: the tree it returns is resolved |
| `IncludeResolver`, `FileSystemResolver` | `api::Resolver`; the `fs` feature's resolver over a root directory is `api::fs::resolver` |
| `IncludeDependency` | `api::Dependency` from `api::include_dependencies` |
| `IncludeWarning`, `IncludeDenial` | diagnostics (`api::Entry`) of `parse_with_diagnostics` and `render_with_diagnostics` |
| `IncludeRegion`, `IncludeRegionError`, `IncludeRegionMode` | `api::include_region` with `api::Region` and `api::RegionError`, see [Include regions](#include-regions-in-the-02-patch-series) |
| `DEFAULT_MAX_DEPTH`, `DEFAULT_MAX_FILE_BYTES` | `Includes::depth` and `Includes::bytes`: a host may lower them below the limits of `data/limits.json`, never raise them |
| `DEFAULT_MAX_RESOLVER_CALLS`, `DEFAULT_MAX_WARNINGS` | gone: 0.2 has no resolver-call or warning budget |
| `LintWarning`, `accessibility`, `AccessibilityDiagnostic`, `AccessibilitySeverity` | `api::lint` returns `api::Entry` rows; the accessibility checks are catalog rules |
| `Options::lint_caption_looking_paragraph` | the catalog rule `caption-looking-paragraph`. It is on by default, where the 0.1 option was off; turn it off with `LintOptions::rules` (`"caption-looking-paragraph"` to `RuleSetting::Off`) |
| `html_import`, `html_to_carve`, `HtmlImportOptions`, `HtmlImportMode`, `HtmlImportResult`, `HtmlImportReport`, `HtmlImportError`, `HtmlImportDiagnostic`, `HtmlImportDiagnosticCode`, `HtmlImportSeverity`, `MAX_HTML_IMPORT_DEPTH` | `api::import_document` with `HtmlImportOptions::default()` (HTML) or the corresponding `MarkdownImportOptions`, `GfmImportOptions`, `DjotImportOptions` or `BbcodeImportOptions` (`raw_html`, `strict_losses`, `adapter`, `list_table`, `labels`). It returns `Imported { tree, source, diagnostics, suppressed_diagnostics }`. For the old node budget, set `HtmlImportOptions::max_nodes`; the JSON option is `maxNodes`. Overflow of either is `Error::ImportLimit`, whose `option` names `MaxNodes` or `MaxDepth` (see [Typed errors](#typed-errors-in-021)). The old `max_depth` is `HtmlImportOptions::max_depth` (JSON `maxDepth`) |
| `HtmlImportAdapter` | `api::ImportAdapter` |
| `markdown_import`, `markdown_to_ast`, `markdown_to_carve`, `try_markdown_to_carve`, `migrate_markdown`, `djot_migrate`, `SourceFormat` | `api::import_document` with `MarkdownImportOptions::default()`, `GfmImportOptions::default()` or `DjotImportOptions::default()` |
| `migrate_case_only_references` | gone from this crate, which has no 0.1 engine to read 0.1 source. Run `carve upgrade --migrate` of the JavaScript engine (`npm install -g @markup-carve/carve`) on each stored 0.1 file: it respells a cross-reference or reference label that misses its only target by case, record `case-reference` (U-429 of [`spec/0.2/UPGRADING.md`](https://github.com/markup-carve/carve/blob/main/spec/0.2/UPGRADING.md)). On 0.2 source, `api::lint` reports such references |
| `migration_raw_heading_ids`, `fragment_fixup_diagnostic` | gone: the import decides these itself and reports them in `Imported::diagnostics` |
| `MigrationReport`, `MigrationDiagnostic`, `MigrationConfidence`, `MigrationFidelity`, `ImportConfidence`, `ImportFidelity`, `conversion_diagnostics`, `ConversionDiagnostic`, `ConversionDiagnosticCode`, `ConversionDiagnostics`, `ConversionPos`, `to_conversion_diagnostics_json`, `DEFAULT_MAX_CONVERSION_DIAGNOSTICS` | `Imported::diagnostics` and `suppressed_diagnostics`; the directory run writes `migration-report.json` |
| `bbcode_migrate`, `BbcodeImportError`, `BBCODE_MAX_INPUT_LENGTH` | `api::import_document` with `BbcodeImportOptions::default()` returns a typed 3.0 tree, canonical source and a loss record. `carve import --from bbcode` uses the same path. The 262,144-byte input limit remains. There is no separate source-only converter. |
| `CarveExtension`, `BeforeRenderContext`, `BlockMatch`, `InlineMatch`, `MatcherContext`, `StaticRenderers` | `api::Extension`, `ExtensionDeclaration`, `Renderer`, `RenderContext` and `DocumentTransform`, registered with `Carve::register_extension` |
| `Autolink`, `Citations`, `CodeCallouts`, `CodeGroup`, `ColorSwatch`, `ExternalLinks`, `FencedRender`, `Glossary`, `HeadingNumbers`, `HeadingPermalinks`, `HeadingReference`, `Index`, `ListTable`, `MathBlock`, `SmartQuotes`, `Spoiler`, `TableOfContents`, `TocPlacement`, `TabNormalize`, `Wikilinks` | the factories of `api::extensions`: `autolink`, `citations`, `code_callouts`, `code_group`, `color_swatch`, `external_links`, `fenced_render`, `glossary`, `heading_numbers`, `heading_permalinks`, `heading_reference`, `index`, `list_table`, `math_block`, `smart_quotes`, `spoiler`, `table_of_contents`, `toc_placement`, `tab_normalize`, `wikilinks` |
| `Tabs`, `TabsMode`, `TabsOptions`, `ImgFence` | the standard extensions `carve.tabs` and `carve.imgFence.img`, enabled with `Carve::enable_standard`; `StandardOptions::with_tabs_mode` takes the tabs mode |
| `HeadingLevelShift`, `HeadingLevelShiftOptions` | `RenderOptions::heading_shift` |
| `CslEntry`, `CslName`, `CslDate` | `CitationsOptions::bibliography`, a list of `CslItem` CSL-JSON values |
| `SocialLinkKind`, `SocialLinkResolver`, `SocialLinkResolverInput` | `api::Social` and `RenderOptions::social_resolvers` (`SocialResolvers`, `SocialRequest`) |
| `parse_experimental_event_blocks`, `parse_experimental_event_blocks_with_options` | gone, together with the experimental event parser and its two Cargo flags |
| `Stamp`, `StampForm` | gone: version stamps belong to the 0.1 upgrade flow |

The `ReversibleAstPatch` row describes the 0.2.0 release and is retained for the 0.1 compatibility ledger. In 0.2.x, `api::ReversibleTreePatch` restores offline undo as a version 2 JSON Patch pair bound by SHA-256 fingerprints of both endpoint trees. The 0.1 wire form is not accepted.

## Include regions in the 0.2 patch series

`api::region_lines(source, name, code) -> Result<(usize, usize), &'static str>` is gone. Call `api::include_region(text, name, &RegionOptions) -> Result<Region, RegionError>`, the call carve-js names `includeRegion(text, name, { code })` and carve-php `Carve::includeRegion()` (carve#7844). `Region` carries the selected `text` beside the first and last line (`start`, `end`); a code region's text is its payload, one line feed after each line. `RegionError` is `Malformed` or `Missing`, and `reason()` or `Display` gives the carve-js reason text.

```rust
// Before
let (start, end) = api::region_lines(source, "r", false)?;

// After
let region = api::include_region(source, "r", &api::RegionOptions::default())?;
let (start, end, text) = (region.start, region.end, region.text);
```

## ProseMirror bridge in the 0.2 patch series

The `api::prosemirror` save call takes the host and the bridge options. It reads JSON text, a `serde_json::Value`, or a typed `PmNode` (carve-rs#5628, carve#8042):

| 0.2.0 | 0.2.1 |
|---|---|
| `to_prosemirror(&tree)`, `to_prosemirror_with(&tree, &options)` | `to_prosemirror(&tree, &options)` |
| `from_prosemirror(json)`, `from_prosemirror_with_report(json, &options)`, `from_prosemirror_value(&value, &options)` | `from_prosemirror(&carve, doc, &options)`, which returns the `ProseMirrorImport` report; `.tree` is the tree |
| `prosemirror_to_carve(json, &write)`, `prosemirror_to_carve_with(json, &options, &write)` | `carve.write(&from_prosemirror(&carve, doc, &options)?.tree, &write)` |
| `prosemirror_tree_value(&value, &options)` | `from_prosemirror(&carve, doc, &options)?.tree` returns the checked tree |
| `ProseMirrorDoc::json` field | `ProseMirrorDoc::json()` |
| `ProseMirrorImport::origins: Vec<Option<i64>>` | `Vec<Option<usize>>` |
| `IgnoredAttribute::type_` | `IgnoredAttribute::node_type` |
| `ProseMirrorError::Invalid(String)` | `api::Error::ProseMirror { pointer, reason, message }` for editor document and mapping refusals; engine errors keep their own variants |
| `MappingEntry::Declared { as_, class, attributes, content, carve }` | `MappingEntry::Declared(Declared)`; `Declared::new(Placement::Block, class)` for `as: "div"`, `Placement::Inline` for `"span"` |
| `MappingEntry::Callback { to_tree, from_tree, carve }` | `MappingEntry::Callback(Callback)`; `Callback::new(to_tree, from_tree)` |
| `prosemirror_names() -> Vec<(&str, &str)>` | `prosemirror_names() -> &'static [KitName]`, each with `prosemirror` and `tree_type` |

The `Context` trait a callback receives is sealed: only the bridge implements it. Its child methods take and return typed editor or AST nodes according to the conversion direction. `ProseMirrorDoc.doc` is a `PmNode`; use `.json()` when calling the editor. Mapping entries declare preserved `attributes` and intentionally dropped `ignored_attributes`. See [UPGRADING.md](../UPGRADING.md) for the 0.2.1 callback signatures.

```rust
// Before
let doc = to_prosemirror(&tree)?;
let source = prosemirror_to_carve(&doc.json, &WriteOptions::default())?;

// After
let carve = Carve::new();
let options = ProseMirrorOptions::default();
let doc = to_prosemirror(&tree, &options)?;
let saved = from_prosemirror(&carve, &doc.json(), &options)?;
let source = carve.write(&saved.tree, &WriteOptions::default())?;
```

## Import entry point in the 0.2 patch series

`api::import_document(input, &options)` (or `Carve::import_document`) is the one import call, as carve-js `importDocument(input, options)` (carve-rs#5629). The option struct selects the format. Shared loss settings live in `common`; HTML budgets are fields of `HtmlImportOptions`:

| 0.2.0 | Now |
|---|---|
| `Carve::import_from(input, format, &opts, &limits)` | `Carve::import_document(input, &opts)` with the matching target option struct; `limits` moved to `opts.common.allow_losses` and `opts.common.max_losses` |
| `Carve::import_from_with_heading_ids(input, format, &opts, &limits, &ids)` | `import_document` with `MarkdownImportOptions.preserve_heading_ids = Some(ids)` or `GfmImportOptions.markdown.preserve_heading_ids = Some(ids)`; Markdown and GFM only, as before |
| `LossOptions`, `ImportBudget` | `HtmlImportOptions.common` loss fields and its `max_nodes`, `max_depth` fields |
| `MarkdownDialect::abbreviations: Option<bool>` | `api::Abbreviations`: `None` is `Auto`, `Some(true)` is `On`, `Some(false)` is `Off` |
| `ImportOptions::from_json`, `MarkdownDialect::set`, `MarkdownDialect::NAMES`, `ImportAdapter::runs_note_pass` | gone from the public API; JSON options go through `api::json::call` |
| `try_migrate_markdown_for_directory`, `try_migrate_markdown_for_directory_with_destinations` | gone from the public API: use `carve import --from gfm --directory`, or `import_document` with `GfmImportOptions::default()` for one document |

`import_document` now refuses an option the format does not read for HTML input too (`math` and the dialect switches with `Error::Option`), as the JSON boundary and carve-js do.

```rust
// Before
let imported = Carve::new().import_from(input, ImportFormat::Gfm, &ImportOptions::default(), &LossOptions::default())?;

// After
let imported = Carve::new().import_document(input, &GfmImportOptions::default())?;
```

## Tree calls in the 0.2 patch series

Every tree call takes its reader settings as one trailing options reference, as carve-js takes a trailing options object (carve-rs#5631). The `_with` twins are gone, and so are the `Option<&str>` shorthand of `apply_patch` and the function `lint_with_suppressed`.

| 0.2.0 | 0.2.1 |
|---|---|
| `decode_tree(json)`, `decode_tree_with(json, read)` | `decode_tree(json, &read)` |
| `validate_tree(tree)`, `validate_tree_with(tree, read)` | `validate_tree(tree, &read)` |
| `merge_tree(base, ours, theirs)`, `merge_tree_with(.., read)` | `merge_tree(base, ours, theirs, &read)` |
| `apply_patch(tree, patch, None)` or `(.., Some(fingerprint))` or `(.., options)` | `apply_patch(tree, patch, &options)`; set `options.fingerprint` |
| `create_reversible_tree_patch(.., read)`, `apply_reversible_tree_patch(.., read)` | the same calls with `&read` |
| `summarize_tree_changes(before, after)` | `summarize_tree_changes(before, after, &read)`; when `read` carries declarations or annotations, both trees are checked with it first (C2-T-073) |
| `create_source_patch(snapshot, target)` | `create_source_patch(snapshot, target, &read)` (C2-T-066) |
| `format_source_patch(&[u8], &options)` | `format_source_patch(text_or_bytes, &options)` |
| `apply_source_patch(&[u8], patch)`, `apply_source_patch_text(&str, patch)` | `apply_source_patch(source, patch)`: `String` for `&str`, `Vec<u8>` for `&[u8]` (C2-T-068) |
| `migrate_tree(&Value, &options)` | `migrate_tree(&str, &options)`, the JSON text as `decode_tree` takes it |
| `Migrated.envelope: Option<String>` | `MigrationResult.envelope: Option<TreeEnvelope>`; `TreeEnvelope::json()` gives the text |
| `lint(..) -> Vec<Entry>`, `lint_with_suppressed(..) -> (Vec<Entry>, usize)` | `lint(..) -> LintResult { diagnostics, suppressed_diagnostics }`, two fields that `ParseResult` and `RenderResult` have too |
| `LintArgument::lint_with_suppressed` | gone with `LintArgument`; a prepared handle has `PreparedLint::lint()` |
| `api::Range` | `api::ByteRange`; the wire member is still `range` |
| `TablePreservationReport.assessment: &'static str` | `TableAssessment::TableStructureV2`; `name()` and the wire value are `table-structure-v2` |

Use `TreeReadOptions::default()` where no declarations or annotations apply.

```rust
// Before
let tree = api::decode_tree(&json)?;
let entries = api::lint(source, &LintOptions::default())?;
let text = api::apply_source_patch_text(source, &patch)?;

// After
let tree = api::decode_tree(&json, &api::TreeReadOptions::default())?;
let entries = api::lint(source, &LintOptions::default())?.diagnostics;
let text: String = api::apply_source_patch(source, &patch)?;
```

## Crate root and engine modules in the 0.2 patch series

The 0.2.0 crate root still exported the engine's own modules (`ast`, `attr`, `block`, `chars`, `diagnostic`, `hash`, `html`, `include`, `inline`, `lint`, `options`, `reader`, `resolve`, `snippet`, `source`, `tables`, `tree`) and root calls such as `carve::render`, `carve::try_render`, `carve::tree_json`, `carve::parse_in` and `carve::Arena`, hidden from the documentation but importable. They are private now. The public crate is `api`, `export`, `profile` (with the `unstable-profile` feature) and `run_command_line` (with `fs`). Every documented item has a path under `api`:

| 0.2.0 path | Now |
|---|---|
| `carve::options::{Options, HeadingIds, Mode, Profile, Social, SoftBreak, UrlPolicy}` | the same names under `api`; `Options` is `api::RenderOptions`, and a parse takes `api::ParseOptions` |
| `carve::options::{CodeBlockRenderer, CodeBlockFn}` | `api::CodeBlockRenderer`, `api::CodeBlockFn` |
| `carve::options::{SocialResolvers, SocialResolver, SocialRequest, SocialKind, SocialFn}` | the same names under `api` |
| `carve::include::{Includes, Request, Resolver, Cause, Dependency}` | the same names under `api` |
| `carve::include::fs::{resolver, resolver_with, RootError}` | `api::fs::{resolver, resolver_with, RootError}` |
| `carve::include::region_lines` | `api::include_region`, see [Include regions](#include-regions-in-the-02-patch-series) |
| `carve::lint::LintOptions` | `api::LintOptions`; lint runs through `api::lint` |
| `carve::reader::TreeError` | `api::TreeError` |
| `carve::ast::owned::*` | `api::ast::*` |
| arena node structs such as `carve::ast::BlockExtension` and `carve::ast::CodeBlock` | the owned `api::ast::*` types; the arena family is not public (carve-rs#5800) |
| root `IncrementalParse`, `ParserSnapshot`, `TextChange`, `parse_snapshot`, `parse_snapshot_with_prior_tree`, `reparse` | the same names under `api::incremental`, behind the `unstable-incremental` feature; `IncrementalParseError` is `api::Error` and `parse_snapshot_with_identity` is gone |
| root `StreamingSession`, `StreamingSnapshot` | the same names under `api` |
| `StreamOutcome`, `try_render_html_streaming` | gone: 0.2.0 defines no streaming renderer. Use `api::render`; for appended input use `api::StreamingSession` (C2-T-056) |
| root `try_migrate_markdown_for_directory*` | gone, see [Import entry point](#import-entry-point-in-the-02-patch-series) |
| root `render`, `try_render`, `render_with_diagnostics`, `tree_json`, `to_json`, `parse`, `parse_in`, `parse_resolved*`, `render_tree*`, `Rendered`, `RenderError`, `Arena` | the calls of `api` (`api::render`, `api::render_with_diagnostics`, `api::parse`, `api::encode_tree`, `api::render_tree`); errors are `api::Error` |

```rust
// Before: use carve::include::fs::resolver; use carve::options::Profile;
// After:  use carve::api::{fs::resolver, Profile};
```

## Command line

The flags below were in the 0.1 `carve` command and have no row in [`spec/0.2/UPGRADING.md`](https://github.com/markup-carve/carve/blob/main/spec/0.2/UPGRADING.md), which maps the other removed flags (`--ast`, `--json`, `--safe`, `--static`, `--citation-mode`, `--tabs-mode` and more). `carve <command> --help` lists the 0.2 flags.

| 0.1 flag | 0.2 |
|---|---|
| `--html`, `--markdown`, `--md`, `--plain`, `--plain-text`, `--ansi` | `render --to html\|markdown\|plain\|ansi` |
| Profile-aware plain and ANSI export | Set `PlainTextExportOptions.common.profile` or `AnsiExportOptions.common.profile`; `render --to plain\|ansi --profile minimal` preserves degraded text such as `[img: a]` |
| ANSI renderer without colors | Set `AnsiExportOptions.use_colors` to `Some(false)`, or use `render --to ansi --no-color` |
| `--carve`, `--to carve` | `carve fmt` writes Carve source; `carve flatten` writes it with includes expanded |
| `--interactive` | `render --mode interactive` (the default); `--mode static` replaces `--static` |
| `--max-depth`, `--max-bytes` (render, fmt, flatten, lint) | gone: the command uses the include limits of `data/limits.json`, 16 levels, 8 MiB and 1,000 includes. A library host lowers them with `Includes::depth`, `Includes::bytes` and `Includes::count` |
| `--max-resolver-calls` (render, fmt, flatten, lint) | gone: one expansion tests at most 1,000 includes, refused ones too, and reports `include-budget` past that (C2-N-067) |
| `--max-warnings` (render, fmt, flatten, lint) | gone: no warning budget in 0.2 |
| `--profile-base-host` | gone from the command line; library hosts set `LinkPolicyOptions::base_host` on `api::extensions::link_policy` |
| `--stamp`, `--stamp-block` (fmt), `--stamp-info`, `--stamp-check` | gone: version stamps belong to the 0.1 upgrade flow |
| `carve migrate` | `carve import --from html\|markdown\|gfm\|djot`; a Markdown folder is `carve import --from gfm --directory SOURCE --output TARGET` |

## Results that change in 0.2

The 0.1.14 test suite pins outputs that 0.2 changes on purpose. Each entry gives the input, the 0.1.14 result, the 0.2 result of the `carve` command on this crate, and the clause or data row that decides it. In the inputs and outputs, `\n` is a line break and `\t` a tab, as in a Rust string literal. Where [`spec/0.2/UPGRADING.md`](https://github.com/markup-carve/carve/blob/main/spec/0.2/UPGRADING.md) has a row for the same shape, the entry names it.

### HTML import (`carve import --from html`, `api::import_document`)

- An authored `style` stays. `<blockquote style="color:red">x</blockquote>` imported as `> x` in 0.1.14; 0.2 writes `{style=color:red}\n> x\n`. A style value with a URL is kept in source too: `{style=background:url(https://e.x/a.png)}` renders as `<blockquote style="">`, blanked at render (C2-M-055, C2-H-162).
- A trailing `footer` in a quote is a quoted div. `<blockquote><p>To be</p><footer>Hamlet</footer></blockquote>` imported as two quoted paragraphs; 0.2 writes `> To be\n>\n> :::\n> Hamlet\n> :::\n` and reports `import-element-mapped` (the `footer` row of `spec/0.2/data/import-html.json`, C2-M-056, C2-M-060).
- `samp` is a span. `<p><samp>out</samp></p>` imported as `[out]{samp}`; 0.2 writes `[out]{}` and reports `import-element-mapped` (the `samp` row of the same file, C2-M-056, C2-M-057). U-425 covers the source side of `samp`.
- An empty code label keeps one space before its bracket. `<pre data-carve-label=""><code>x\n</code></pre>` wrote the fence with `[]` glued to it; 0.2 writes `` ``` []\nx\n```\n `` (C2-W-040).
- A soft break stays a line break. `<p>a  b\n c</p>` imported as `a b c\n`; 0.2 writes `a  b\nc\n` and reports `import-whitespace-normalized` (C2-M-015, C2-W-151).
- `data-task-state` takes only a valid state. For `<li data-task-state="X"><input type="checkbox" checked disabled> a</li>` 0.1.14 kept the attribute; 0.2 drops it with `import-attribute-dropped` and writes `- [x] a`. A `%` value is dropped the same way and an unchecked box writes `- [ ] odd`. `data-task-state="x"` on an unchecked box wrote an open task with the attribute; 0.2 writes `- [x] a` (C2-M-032).
- A comment that leaves a table cell unspellable is reported. `<table><tr><td><p>a</p>\n\n<!-- note\n|x\n --></td></tr></table>` imported as `| a |\n`; 0.2 writes the same source and reports `structure-unspellable` for the cell (C2-M-038, C2-W-117). In 0.2.0 `carve import` exited 1 with `writer-refused` here; see "`carve import` writes the nearest source" below.

### Markdown, GFM and Djot import

- GFM bullets are written as `-`. `* one\n* two\n` imported unchanged; 0.2 writes `- one\n- two\n` (C2-A-054).
- Two GFM lists split by a bullet change, `* x\n+ y\n`, imported as `* x\n\n- y\n`; 0.2 uses `-` for both and writes three blank lines between them, `- x\n\n\n\n- y\n` (C2-W-028).
- A GFM table that interrupts an item's paragraph gets a blank line before it. `- paragraph\n  a|b\n  -|-\n  c|d\n- x\n` imported as `- paragraph\n  |= a |= b |\n  | c | d |\n- x\n`; 0.2 writes `- paragraph\n\n  |= a |= b |\n  | c | d |\n- x\n`, still a tight list (C2-B-019, C2-W-030).
- Decoded line-ending entities stay line breaks. Markdown `foo&#10;&#10;bar`, `a&#13;# b` and `a&NewLine;- b` rendered as `<p>foo  bar</p>`, `<p>a # b</p>` and `<p>a - b</p>`; 0.2 imports `foo\nbar`, `a\n# b` and `a\n- b`, each one paragraph (C2-M-001, C2-H-203).
- Leading whitespace of a continuation line is dropped. GFM `x\n&#32;second\n` imported as `x\n second\n`; 0.2 writes `x\nsecond\n`, and `carve fmt` turns native `x\n second\n` into the same (the "Lines and columns" rule of `spec/0.2/syntax-blocks.md`).
- A GFM hyphen line followed by U+000B or U+000C stays paragraph text. For `x\n---\f\nz\n`, 0.1.14 made a setext heading `## x`; a setext underline allows only trailing spaces and tabs, and the control is content in a delimiter row, so 0.2 writes `x\n-\--\f\nz\n`, one paragraph (C2-T-003).
- Task-shaped pairs outside GFM are escaped. `- [-] foo`, `- [_] foo`, `- [!] foo`, `- [>] foo`, `- [?] foo` and `- [/] foo` imported unescaped; 0.2 writes `- \[-] foo` and so on, so the pair stays text under the task marks of C2-B-046.
- An empty task item in a Djot note is written with an empty comment. `[^1]: + [x]\ntext\n\nt[^1]\n` imported as `[^1]: - [x] {empty}\n\ntext\n\nt[^1]`; 0.2 writes `[^1]: - [x] %%\n\ntext\n\nt[^1]\n` (C2-W-024, C2-W-055).
- An unclosed quoted Djot fence gets its closer. `> ```\n> code\n\n- a\n\n  - b\n` imported the fence without a closer; 0.2 writes `> ```\n> code\n> ```\n\n- a\n  - b\n` (C2-W-033).
- A Djot `^` with no space after it needs no escape. `| a |\n^cap\n` imported with `\^cap`; 0.2 writes `^cap`, which stays a paragraph because a caption marker needs a space (C2-B-146).
- An invalid Djot div class remains paragraph text. For `::: :x\nbody\n:::\n`, 0.1.14 made a div with class `:x`; 0.2 writes `\::: :x\nbody\n\:::\n` because Djot div classes cannot start with `:` (C2-B-127).
- Nested Djot bullet markers remain list items. For `- a\n- - -\n-\n`, 0.1.14 made the middle marker run a thematic break; 0.2 writes `- a\n- - - %%\n- %%\n` (C2-B-058, C2-B-136).
- An indented line after an empty Djot reference destination is the destination, also when it ends in a space. For `[t][r]\n\n[r]:\n  ![a \n  ![b](x)](y)\n`, 0.1.14 kept an image after the definition; 0.2 writes `[t](![a![b](x)](y))\n` (carve#7495).
- Spaces and tabs after the destination of a Djot link definition are dropped. `[x][r]\n\n[r]: /u \n` imported as text, with the definition line as `[r]\: /u`; 0.2 writes `[x](/u)\n`, and a destination that goes on in an indented `/v` line gives `[x](/u/v)` (carve#7495).

### Parsing and HTML

- A code block's info-string title goes to `<pre>`, its block attributes to `<figure>`. For `{title="attr"}\n```php "hdr"\nx\n```\n^ cap\n` 0.1.14 wrote no `<pre title>`; 0.2 writes `<figure title="attr">` and `<pre title="hdr">` (C2-H-048, C2-H-063).
- Whitespace before a line comment is dropped: `a\t %% c\n` rendered `<p>a\t</p>`, 0.2 renders `<p>a</p>` (C2-I-002).
- An attribute line above an abbreviation definition belongs to the definition. `{#i}\n*[A]: b\n\ne\n` rendered `<p id="i">e</p>`; 0.2 renders `<p>e</p>` (C2-B-091, C2-B-095). U-244 covers the footnote-definition shape.
- An attribute line above a reference definition reaches the links that use it. `{.a}\n[ex]: /u {.b}\n\n[E][ex] and text\n` rendered `<p class="a"><a href="/u" class="b">E</a> and text</p>`; 0.2 renders `<p><a href="/u" class="a b">E</a> and text</p>` (C2-B-091).
- An attribute line before a braced comment ends at the blank line. `{#a}\n{% c %}\n\np\n` rendered `<p id="a">p</p>`; 0.2 renders `<p>p</p>` (C2-B-092).
- A braced comment between list items splits the list. `- a\n\n{% c %}\n\n- b\n` was one loose list; 0.2 renders two tight lists (C2-I-025, C2-B-025).
- No break beside a comment line. `{% c %}\nx\n` rendered `<p>\nx</p>`; 0.2 renders `<p>x</p>`. `{% c %}\` with a trailing backslash rendered `<p><br>\n</p>`; 0.2 renders nothing (C2-H-019, C2-H-069).
- A refused brace run in a quote is a braced comment. In `> a\n> {% c\n> { d\n> { e\n> f %}\n> # h\nlazy\n`, 0.1.14 rendered `# h` as a heading and `lazy` outside the quote; 0.2 renders `<blockquote><p>a\n# h\nlazy</p></blockquote>` (C2-I-025, C2-B-024).
- A caption below a description's image attaches without the old column test. `:: t\n: ![a](x.png)\n ^ cap\n` rendered `^ cap` as text; 0.2 renders a `<figure>` with `<figcaption>cap</figcaption>` in the `<dd>` (C2-B-146, C2-B-147).
- Definitions nest in no container. In `[^f]: outer\n\n  [^g]: mid\n\n  [r]: /url\n    TAILWORD\n\nx[^f] [^g] [t][r]\n`, 0.1.14 registered `[^g]` and `[r]`; 0.2 renders only the note `fn1`, with `[^g]: mid` and `[r]: /url\nTAILWORD` as paragraphs in it and `[^g]` and `[t][r]` as text (C2-B-081). U-038 shows the same rule for quotes and items.
- A quote mark continues an open paragraph. `> a\n> > ```\nc\n` opened a nested quote with an empty code block and a top-level `c`; 0.2 renders one quote paragraph `a\n&gt; ```\nc`. In `> a\n> > ```\n> ```\ny\n` the second line is paragraph text too, and the third opens a fence in the outer quote (C2-B-024).
- Lazy lines after a caret line. `^ p\n- x\n  > q\n` was a paragraph and a quote; 0.2 renders one paragraph `<p>^ p\n- x\n&gt; q</p>` (C2-B-024). `- ^ c\n 1. x\n` was two sibling lists; 0.2 nests the ordered list in the bullet item (C2-B-015, C2-B-025).
- Lazy lines in a description. `:: t\n: d\n\n   {.c\n  }\n- s\n` ended with a list; 0.2 keeps `{.c\n}\n- s` as a paragraph of the description. `:: t\n: d\n   {.c}\npara\n` ended the description before `para`; 0.2 renders `<dd>d\n{.c}\npara</dd>` (C2-B-024).
- A marker between two list columns joins the deeper list. `- a\n  - x\n - s\n` gave an outer sibling `s`; 0.2 nests `x` and `s` as siblings (C2-B-055).
- A closer owned by the opener's quote and item closes the fence. `> - a\n>     - child\n>     ```\n>       ```\nafter\n` rendered a code block holding two spaces and three backticks; 0.2 renders the block empty (C2-B-109).
- A comment-only line below an item's column closes the item. `- a\n\n  ```\n%% c\n  ```\n` kept the fence in the item; 0.2 closes the item and its fence at `%% c`, and the indented fence line opens a top-level code block (C2-B-026, C2-B-137, C2-B-111). In `- a\n\n  ```\n  p\n%% c\n  q\n  ```\n` the fence in the item holds only `p`, `q` is a top-level paragraph, and the last fence line opens an empty code block. U-021 covers the tight-list part.
- A comment opener in a line block hides the line. `::: |\n    %%%\n:::\n` rendered `<p>&nbsp;&nbsp;&nbsp;&nbsp;%%%</p>` in the line block; 0.2 renders the line block empty (C2-B-123).
- The pair scan of a slash after a tab. `a /x\t/y/ b` rendered one emphasis span holding `x\t/y`; 0.2 renders `/x\t` as text and `<em>y</em>` (C2-I-047 to C2-I-051).
- With `--source-lines`, a div stamps the line its attribute line starts on. `{.box}\n:::\nPara\n:::\n` gave the `<div>` `data-source-line="2"`; 0.2 gives `1`, and the paragraph keeps `3` (C2-H-016). U-287 and U-288 cover other source-line changes.
- The static fallback of a diagram fence has no diagram class. With `carve.fencedRender.mermaid`, `--mode static` and no build renderer, ```` ``` mermaid\ngraph TD; A --> B\n``` ```` rendered `<pre class="mermaid"><code class="language-mermaid">`; 0.2 renders `<pre><code class="language-mermaid">` and reports `extension-fallback-rendered` (C2-X-061).

### The formatter (`carve fmt`, `Carve::format`)

- A literal-text span takes the shortest delimiter its value lacks: ```` !```a``b``` ```` stayed as written; 0.2 writes ``` !`a``b` ``` (C2-W-077).
- A div names its first class in the opener: `{.line-block}\n:::\na\nb\n:::\n` stayed as written; 0.2 writes `::: line-block\na\nb\n:::\n` (C2-W-039).
- Text escapes are repaired from the tree: `Literal \-\- and \.\.\. and \" must stay escaped.` stayed as written; 0.2 writes `Literal -\- and \... and \" must stay escaped\.` with the same HTML (C2-W-088).
- A blank line before a list in a note or description stays. `x[^n]\n\n[^n]: e\n\n  - a\n` became `x[^n]\n\n[^n]: e\n  - a\n` and `:: t\n: e\n\n  - a\n` became `:: t\n: e\n  - a\n`; 0.2 keeps both inputs unchanged (C2-W-024, C2-W-030, C2-W-055, C2-W-060).
- A header mark is written only on a header cell: `|a|= <|\n` became `| a |= < |`; 0.2 writes `| a | < |` (C2-W-062, C2-W-063).
- `lang` stays a key: `[x]{lang=fr}` became `[x]{:fr}` and `[x]{lang=""}` became `[x]{:}`; 0.2 writes `[x]{lang=fr}` and `[x]{lang}`. Only the language field of `:tag` is written as the shorthand (C2-I-029, C2-A-037, C2-W-048). U-240 and U-192 cover the `:tag` spellings themselves.
- A comment fence is stripped by its opener's indent. In `- head\n\n    %%%\n    a\n%%%\n    %%%\n    b\n    %%%\n\n  tail\n` the comment values were `"  a"` and `"  b"`; in 0.2 they are `"a"` and `"b"`, and `fmt` writes the fences at the item's column (C2-B-029).
- Comment spacing follows C2-W-059 and the innermost open container owns a standalone comment (C2-B-138). Each of these stayed unchanged in 0.2, where 0.1.14 changed it:
  - `> a\n> %% b\n` (0.1.14 added a blank quoted line before the comment),
  - `- a\n\n  ```\n  x\n  ```\n  %% n\n  %% t\n- b\n` (0.1.14 added a blank before the comments and before `- b`),
  - `%% a\n%% b\n` (0.1.14 added a blank between them),
  - `> a\n> %% b\n>\n> %% c\n` (0.1.14 added a blank quoted line after `a`).

  `- a\n  %% n\n\n  %% t\n- b\n` became `- a\n\n  %% n\n  %% t\n\n- b\n`; 0.2 keeps the blank between the comments and writes `- a\n  %% n\n\n  %% t\n\n- b\n`. `- - s\n  %% note\n  ```\n  y\n  ```\n- next\n` stayed as written; 0.2 writes the comment at the inner item's column and a blank before the fence, `- - s\n    %% note\n\n  ```\n  y\n  ```\n- next\n`.
- A delimited comment: `a {%\nA b\n%} c\n` became `a {%\nA b\n %} c\n`, and 0.2 writes the same. An empty comment, `a {%  %} b`, is written `a {%%} b` (C2-W-059).
- Supplied trees (`fmt --from-ast`, `Carve::format` on a decoded tree):
  - A code value that starts with a line break, `` {"type":"code","value":"\n`"} `` between the texts `before` and `after`, was refused as unspellable; 0.2 writes ``` before ``\n` `` after ``` (C2-W-077).
  - A line comment value that ends in a space, such as text `"x "` before a comment `"y "`, was written `x %% y`; 0.2 reports `field-unspellable` and returns no source (C2-W-117, C2-W-134).
  - Text `x_` before the tag `#tag` was refused; 0.2 writes `x_#tag y`, which reads back as the same tree, because `_` is not a letter or number (C2-I-090).
  - A tree whose `extensions` list the written source does not give back reports `field-unspellable` at `/extensions`, and `write` returns no source (C2-W-167).

### Markdown export (`render --to markdown`, `export::to_markdown`)

These inputs are the 0.2 sources that the upgrade rows give for the 0.1.14 test inputs.

- A thematic break in a nested list: `- - text\n\n  ***\n- c\n` (U-018) exported as `- - text\n  ---\n\n- c\n`, which GFM reads back as a loose list; 0.2 writes `- - text\n\n  ---\n- c\n`.
- Two quotes in an item (U-014): `- x\n\n  > q\n\n  > r\n` exported as one quote, `- x\n  > q\n  > r\n`; 0.2 writes `- x\n  > q\n\n  > r\n`, two quotes on GFM import.
- A body row before the header row: `|{>} R1 |\n|= H2 |\n| D |\n` (U-162) exported with the header moved up, `| H2 |\n| --- |\n| R1 |\n| D |\n`; 0.2 keeps the row order behind an empty GFM header, `|  |\n| ---: |\n| R1 |\n| H2 |\n| D |\n`, and reports `table-header-row-demoted`. The HTML of the Carve source is the same in both versions.
- An abbreviation definition is left out, because Markdown readers show its line as text: `*[A]: b\n\nA\n` exported as `*[A]: b\n\n<abbr title="b">A</abbr>\n`; 0.2 writes `<abbr title="b">A</abbr>\n`. A definition that no `<abbr>` carries is reported as `markdown-abbreviation-dropped`. Markdown read back into Carve therefore has no definition, and a use of the term added to the Markdown file later gets no expansion (C2-T-084).
- A metadata block that is not the leading frontmatter is left out and reported as `markdown-metadata-dropped`, also in an included file: `Text.\n\n---\nx: 1\n---\n\nMore.\n` exports as `Text.\n\nMore.\n` (C2-T-086).

### Trees and positions

- Smart punctuation nodes: the typed run is `source`, not `value`, and every node carries `glyph`, including `en_dash` (`–`) and `ellipsis` (`…`) (C2-A-098). `carve migrate-ast` converts a 1.x tree.
- A nested list on a tab-led line starts at its marker. In `- a\n\t- b\n\tc\n` the nested list and item started at line 2, column 1, offset 4; in 0.2 at column 2, offset 5 (C2-A-148).
- A list in a description starts at its marker, not at the description's content column. In `:: t\n:  [^f]: note\n\n    - nested\ntail\n` the list started at line 4, column 4, offset 23; in 0.2 at column 5, offset 24. The end stays at offset 37 (C2-A-148).
- A supplied tree with an invalid attribute key is refused. A paragraph with the keys `bad name`, `=breakout` and `data-ok` rendered `<p data-ok="1">x</p>`; `render --from-ast` refuses it with `ast-json-invalid` at `/children/0/attrs/keyValues/0/0` (C2-A-035, C2-A-188).
- A supplied tree deeper than 200 block or inline levels is refused before any writer runs: `carve[ast-json-invalid]: /: tree nesting exceeds 200 levels`, for every `--to` target. 0.1.14 rendered 448-deep trees in its non-HTML writers and 201-deep trees as HTML (C2-A-171).

## Rust writer settings in the 0.2 patch series

The 0.2.0 Rust API put source formatting, tree writing, HTML rendering and export settings into `WriteOptions`. The approved 0.2 patch split makes the stage explicit. For example:

Before:

```rust
let mut options = carve::api::WriteOptions::default();
options.normalize = true;
let source = host.format(input, &options)?;
options.render.profile = carve::api::Profile::Minimal;
let html = host.write_to("html", &tree, &options)?;
```

After:

```rust
let mut format = carve::api::FormatOptions::default();
format.normalize = true;
let source = host.format(input, &format)?;
let mut render = carve::api::RenderOptions::default();
render.profile = carve::api::Profile::Minimal;
let html = host.write_to("html", &tree, &render)?;
let mut export = carve::export::PlainTextExportOptions::default();
export.common.profile = carve::api::Profile::Minimal;
let plain = host.write_to("plain", &tree, &export)?;
```

`Carve::write` takes `WriteOptions` for a supplied tree. `normalize` applies only to `format`; `write` always uses the supplied tree and optional layout sidecar. A named target refuses settings from a different stage.

The same patch gives Rust extension renderers and code-block callbacks typed AST nodes. An extension `Renderer::render` now receives `&api::ast::Node`, the owned node of the public tree, instead of `&serde_json::Value`; match `Node::BlockExtension` or `Node::InlineExtension` to read core fields. `CodeBlockRenderer::new` now receives a `CodeBlockRequest` whose `node` is a `&api::ast::CodeBlock`, so use `request.node.syntax.as_deref()` in place of `node["syntax"]`. The engine's arena nodes are not public (carve-rs#5800). The JSON boundary keeps its existing callback recipe.

```rust
// Before: fn render(&self, node: &serde_json::Value, cx: &RenderContext<'_>) -> Result<String, Error>;
// After:  fn render(&self, node: &api::ast::Node, cx: &RenderContext<'_>) -> Result<Output, Error>;
// Before: CodeBlockRenderer::new(|node, _| node["syntax"].as_str().map(str::to_string));
// After:  CodeBlockRenderer::new(|request| request.node.syntax.as_deref().map(str::to_string));
```

`api::render_view` and `Carve::render_view_tree` now return `api::RenderView`. `view.document()` is an owned typed AST document and `view.origins()` holds typed snippet-copy origins keyed by `RenderNodeIndex`, the schema-declared depth-first node index (document is zero). `view.origin(index)` looks up one origin; `view.into_parts()` takes the document and sidecar. To send the same transient JSON tree over a protocol, use `serde_json::to_value(&view)?`; the JSON `renderView` call is unchanged.

```rust
// Before: let view: serde_json::Value = api::render_view(source, &options)?;
// After:  let view: api::RenderView = api::render_view(source, &options)?;
//         let protocol_tree = serde_json::to_value(&view)?;
```

The `RenderContext` helpers take typed nodes too, so a renderer no longer re-encodes children as JSON. `blocks`, `inlines` and `plain_text` take `&[api::ast::Node]` or `&api::ast::Children` (the node's own children, fallback or a slot), and return the output or text directly instead of a `Result`. `attributes` takes the `api::ast::Node`; the separate `attributes_node` is gone. No render helper takes `serde_json::Value` any more.

```rust
// Before: let body = cx.render_blocks(&serde_json::to_value(node)?["slots"]["body"])?;
// After:  let Node::BlockExtension(ext) = node else { return Err(..) };
//         let body = ext.slot("body").map(|body| cx.blocks(body));
// Before: cx.attributes_node(node)
// After:  cx.attributes(node)
```

The claim side of a host matcher is typed as well. `Claim::node` is the claimed core node as `api::ast::Node` instead of a JSON value, `Claim::file` names the included file it came from, `Claim::source` is a `ClaimSource` record, and `Claim::source_name` takes an `api::ast::Node`. A claimer returns `Option<Claimed>`, a `Claimed::Block` or `Claimed::Inline` extension node, instead of `Option<serde_json::Value>`. Matchers selected over JSON are unchanged.

```rust
// Before: let body = claim.node["children"].clone();
//         Some(json!({"type": "block_extension", "name": "ex.box", "version": "1", "children": [], "fallback": body}))
// After:  let Node::Div(div) = claim.node else { return None };
//         let mut ext = BlockExtension::default();
//         ext.name = "ex.box".into();
//         ext.version = "1".into();
//         ext.fallback = div.children.clone();
//         Some(Claimed::Block(ext))
```

## Export and writer API in 0.2.1 (carve-rs#5627)

0.2.1 settles the export calls and the writer registry so they can grow without another break:

- `export::to_markdown`, `to_plain_text` and `to_ansi` return `Exported`, which includes `suppressed_diagnostics`. The flat `ExportOptions`, `export_to`, and `_with_options` twins are removed from the public API.
- `MarkdownExportOptions`, `PlainTextExportOptions`, and `AnsiExportOptions` each have `common: CommonExportOptions` for shared settings. Markdown owns `heading_shift`, `social` and `roundtrip`; ANSI owns `use_colors`. Use `::default()` to construct these `#[non_exhaustive]` structs.
- `EXPORT_TARGETS` is `&[Target]` and `EXPORT_LOSS_CODES` is `&[DiagnosticCode]`; iterate with `.iter()`.
- `HtmlWriter` and `CarveWriter` are `#[non_exhaustive]`: construct them with `::default()`. `ExportWriter` has a private target: `ExportWriter::new(Target::Plain)`, read it back with `export_target()`.
- `Writer` has a provided method `write_with(&Tree, WriteTargetOptions)`. `Carve::write_to` accepts the options of the selected target, adding the host's quote glyphs and standard extensions. A host writer that only reads `WriteOptions` needs no change.

```rust
// 0.2.0
let mut options = ExportOptions::default();
options.use_colors = Some(false);
let exported = export::export_to(Target::Ansi, &tree, &options)?;
// 0.2.1
let mut options = AnsiExportOptions::default();
options.use_colors = Some(false);
let exported = export::to_ansi(&tree, &options)?;
let suppressed = exported.suppressed_diagnostics;
let writer = ExportWriter::new(Target::Plain);
```

## Extension host in 0.2.1

0.2.1 freezes the extension host (carve#7839, carve-rs#5625). A renderer returns structured output that the host checks and writes; it no longer returns an HTML string (C2-X-083 to C2-X-086).

| 0.2.0 | 0.2.1 |
|---|---|
| `Renderer::render` returns `Result<String, Error>` | returns `Result<Output, Error>`: `Element`, `Output::text`, `Output::fragment`, `Content`, `Output::raw` |
| `Renderer::render` takes `&serde_json::Value` | takes `&api::ast::Node`, the owned node; `api::ast::ArenaNode` and `api::ast::arena` are not public (carve-rs#5800) |
| `RenderContext::escape`, `escape_attribute`, `attribute` | gone: the host escapes and maps `idPrefix` |
| `RenderContext::render_blocks`, `render_inlines` | `blocks`, `blocks_at`, `inlines`, which return `Output::Content` |
| `RenderContext::attributes` returns ` id="..."` text | returns `Vec<Attribute>` pairs |
| `RenderContext::slot` | gone: `BlockExtension::slot(name)` of the node gives the typed slot |
| `RenderContext::options`, `label`, `block`, `captioned` fields | `labels`, `profile`, `url_policy`, `mode`, `source_lines`, `block_depth`, `captioned()` |
| `Extension { renderers, transform, .. }` fields | `Extension::new(..).with_renderer(channel, r).with_transform(t)`, `declaration()` |
| raw HTML from any renderer | `Output::raw` only with `Extension::with_trusted_raw(true)` |
| `DocumentTransform` hidden `supports_*` and `transform_*` methods | `transform` only |
| `extension::InsertTransform`, `SetValueTransform`, `SetLevelTransform` | gone from the library; the JSON `host.documentTransforms` form stays |
| `Matcher` public fields, `Claimer` hidden methods | `Matcher::new(.., claimer)` with `extension()`, `form()`, `name()`; `Claimer::claim` only |
| `HostFields::semantic_keys: Option<&'static [..]>` | `Option<SemanticKeys>`, built with `SemanticKeys::new` |
| `Carve::enable_standard(name, bool)` | `Carve::enable_standard(StandardExtension::Tabs, StandardOptions)`, or `true` / `false` for the renderer flag alone |
| `Carve::enable_standard_tabs_renderer("aria")` | `StandardOptions::new().with_renderer(true).with_tabs_mode(TabsMode::Aria)` |
| `Carve::enable_standard_cite_renderer("author-date")` | `StandardOptions::new().with_renderer(true).with_citation_mode(CitationMode::AuthorDate)` |

```rust
// Before:
// fn render(&self, node: &serde_json::Value, cx: &RenderContext<'_>) -> Result<String, Error> {
//     Ok(format!("<span class=\"badge\"{}>{}</span>", cx.attributes(node), cx.escape("New")))
// }
// After:
// fn render(&self, node: &api::ast::Node, cx: &RenderContext<'_>) -> Result<Output, Error> {
//     Ok(Element::new("span")
//         .with_attribute("class", "badge")
//         .with_attributes(cx.attributes(node))
//         .with_child(Output::text("New"))
//         .into())
// }
```

The standard renderers write the same HTML as in 0.2.0.

## Crate root and command line in 0.2.1 (carve-rs#5634)

- `run_command_line()` read the process arguments and always ended the process. It is now `run_command_line(arguments) -> ExitCode`: pass the arguments after the program name, and return or inspect the status. The `carve` binary is `carve::run_command_line(std::env::args_os().skip(1))`.
- The Cargo feature `profile` is now `unstable-profile`. `carve::profile` is the hook of the `bench/` timing program, outside semver.
- `carve --batch IN OUT` and `carve render --batch IN OUT`, the differential-harness mode, are gone; both are a `usage` error now. Use `carve call` or `api::json::call` for one request at a time.
- `carve region` reports its errors in the category format of C2-T-040: an unknown flag or missing name is `carve[usage]` (status 2), a region the file does not open is `carve[include-unresolved]` (status 1, as before).
- BBCode import reports a block tag flattened inside an inline tag (`[b][code]x[/code][/b]`) as `import-element-mapped`, no longer `import-element-dropped` (carve#7833). `strict_losses` still refuses it.

```rust
// Before
carve::run_command_line();
// After
fn main() -> std::process::ExitCode {
    carve::run_command_line(std::env::args_os().skip(1))
}
```

## Prepared lint, write results and lint options in 0.2.1 (carve-rs#5636)

0.2.1 gives three results and options the names of C2-T-005, carve-js and carve-php:

| 0.2.0 | 0.2.1 |
|---|---|
| `PreparedLint::parse_record()` | `PreparedLint::diagnostics()`; `PreparedLint::suppressed_diagnostics()` is new and returns the include diagnostics the parse record cap left out |
| `Carve::write_with_diagnostics` and `Carve::format_with_diagnostics` return `Written { output, diagnostics }` | They return `WriteResult { source, diagnostics }`. `Carve::write_to` and the `Writer` trait return `WriterResult`, whose text is `output`, since their targets are not all Carve |
| `LintOptions::raw_html` | Removed: `rawHtml` is read by import and render only (`data/options.json`). Lint reads the ids of the default render, which escapes raw HTML, so an `id` inside a raw HTML block is no fragment target, as before with the default `false` |

```rust
// Before
let record = prepared.parse_record();
let text = carve.format_with_diagnostics(source, &options)?.output;
// After
let record = prepared.diagnostics();
let suppressed = prepared.suppressed_diagnostics();
let text = carve.format_with_diagnostics(source, &options)?.source;
```

## Standard extension factories in 0.2.1 (carve-rs#5626)

0.2.1 gives every factory of `api::extensions` one calling convention: one options struct by value, `#[non_exhaustive]` with `Default`. Host callbacks take a request struct and have a decline or error path. The HTML for the same options is unchanged.

| 0.2.0 | 0.2.1 |
|---|---|
| `code_callouts()`, `details()`, `spoiler()`, `glossary()`, `list_table()`, `toc_placement()`, `semantic_span()`, `inline_footnotes_to_parentheses()` | the same names with `CodeCalloutsOptions`, `DetailsOptions`, `SpoilerOptions`, `GlossaryOptions`, `ListTableOptions`, `TocPlacementOptions`, `SemanticSpanOptions`, `InlineFootnotesToParenthesesOptions` (`::default()`) |
| `smart_quotes(&SmartQuotesOptions)` | `smart_quotes(SmartQuotesOptions)` |
| `tab_normalize(4)` | `tab_normalize(TabNormalizeOptions::default().with_width(4))` |
| `default_attributes(vec![("table".into(), vec![("class".into(), "t".into())])])` | `default_attributes(DefaultAttributesOptions::default().with_attribute("table", "class", "t"))` |
| `DefaultAttributes` type alias | `DefaultAttributesOptions` |
| `HostFields::quotes: Option<[String; 4]>` and `HostFields::apostrophe` | `HostFields::quotes: Option<QuoteGlyphs>` |
| `ExportOptions::quote_glyphs: Option<[String; 4]>` and `ExportOptions::apostrophe` | `CommonExportOptions::quote_glyphs: Option<QuoteGlyphs>`: `QuoteGlyphs::new(od, cd, os, cs).with_apostrophe(a)` |
| `QuoteCharacters`, `SMART_QUOTE_LOCALES` | `QuoteGlyphs::for_locale`, `smart_quote_locales`, `is_smart_quote_locale_supported` |
| `Highlighter = Arc<dyn Fn(&str, Option<&str>) -> String>` | `Highlighter::new(\|r: &HighlightRequest\| -> Option<String>)`; `None` keeps the core code block |
| `DiagramBuilder = Arc<dyn Fn(&str) -> String>` | `DiagramBuilder::new(\|r: &DiagramRequest\| -> Result<String, Error>)`; an error writes the fallback with `extension-renderer-failed` |
| `MathBuilder = Arc<dyn Fn(&str, bool) -> String>` | `MathBuilder::new(\|r: &MathRequest\| -> Result<String, Error>)` (`r.tex`, `r.display`) |
| `UrlGenerator = Arc<dyn Fn(&str) -> String>` | `UrlGenerator::new(\|r: &WikilinkRequest\| -> Option<String>)`; `None` keeps the default slug |
| `ColorSwatchOptions: Copy` | `Clone` only |
| `ExternalLinksOptions::rel: String` (`"noopener noreferrer"`) | `Vec<String>` (`["noopener", "noreferrer"]`), as `LinkPolicyOptions::rel` |
| `CitationsOptions::bibliography: Option<Vec<Value>>` | `Option<Vec<CslItem>>`; `CslItem::new(value)` or `value.into()` |
| `fenced_render_name` | gone from the public API; the name is `carve.fencedRender.<word>` |

When `CommonExportOptions::quote_glyphs` is set, its apostrophe is used; the host's `carve.smartQuotes` apostrophe no longer fills in a missing one, because `QuoteGlyphs` always carries one.

## Results that change in the 0.2 patch series

These outputs of carve-lang 0.2.0 change on purpose in the 0.2 patch series.

### The command line surface (carve#7840)

- `carve --version` and `-V` write `carve-rs 0.2.1` instead of `carve 0.2.1` (C2-T-081). A script that needs only the version takes the text after the first space.
- The flags and their short forms come from `data/cli.json`: the shared rows plus the `engine_flags` rows that name carve-rs (`--to`, `--color`, `--quote-locale` on `render`, `--math` and `--directory` on `import`). `-h` and `-V` work on every command (C2-T-008). `--no-math` and `--no-color` follow the usual `--no-name` form.
- `carve fix` refuses `--fix` and `--no-fix` with `usage`; `fix --no-fix` used to run a plain lint.
- `--include-root` is checked before any document is read (C2-T-018, carve#7871): an empty value, a file or a missing path is `usage` also with `--no-includes`, and a file root reads `the include root is not a directory: PATH` instead of `Unreadable`.

### A column-0 plus attaches a block

A lone `+` at column 0 directly under a list item or quote, or a `- +` marker line, now attaches the next block to that host (C2-B-240 to C2-B-253). In 0.2.0 the `+` was text of the item. Descriptions and footnotes are not hosts, and an indented or quote-prefixed `+` does not attach.

Input:

````
- Step one
+
```sh
make
```
- Step two
````

0.2.0 read the item text as `Step one +`, put the code block at the top level, and started a second list at `Step two`. The patch series puts the code block inside the first item, the same tree as the plus-free form:

````
- Step one

  ```sh
  make
  ```
- Step two
````

`carve lint` reports `plus-refused` for a `+` that does not attach. The rule `plus-attach` reports an attaching `+` and is off by default: `carve lint --rules '{"plus-attach":"on"}'` turns it on, and `carve fix` with the same flag writes the plus-free form. To keep a literal plus at that position, write `\+`.

### `carve import` writes the nearest source

`carve import` no longer fails a file because source cannot spell one field or node (carve#7524, C2-T-034). It writes the nearest source (C2-W-117) to standard output, reports each `field-unspellable` or `structure-unspellable` loss on standard error, and exits 0. In 0.2.0 such a file exited 1 with `writer-refused` and wrote nothing. For example, `<table><tr><th>A</th><th scope="row">B</th></tr><tr><td>1</td><td>2</td></tr></table>` now writes:

```
{body-rows=1 body-header-rows=1}
| A | B |
| 1 | 2 |
```

and reports the `scope` it cannot spell. Two cases still fail the file: any loss under `--strict-losses` (category `render-loss`), and a block group the writer gave up on (`writer-refused`, C2-W-133). A pipeline that relied on exit 1 to catch a lost field passes `--strict-losses`. The library calls are unchanged: `import_document` and `import_from` already returned the source with its record.

### Writer escapes follow the Stage B procedure

`carve fmt`, `Carve::format` and tree writes place escapes by the Stage B procedure of C2-W-088, so some inputs get different escapes than 0.2.0 wrote. The output still parses to the same tree and `fmt` stays idempotent. If CI runs `carve fmt --check`, pin the exact crate version, run `carve fmt --write` once after the upgrade, and commit that rewrite on its own.

### The inline spoiler holds its content in `children` (carve#8009)

The `carve.spoiler` node keeps the bracket content in `children`, which its standard renderer writes, and a copy in its fallback (C2-X-064). In 0.2.0 its `children` were empty and the renderer wrote the fallback.

Before:

```json
{"type":"inline_extension","name":"carve.spoiler","version":"1","children":[],"fallback":[{"type":"text","value":"secret"}]}
```

After:

```json
{"type":"inline_extension","name":"carve.spoiler","version":"1","children":[{"type":"text","value":"secret"}],"fallback":[{"type":"text","value":"secret"}]}
```

A render with registered renderers now resolves the view each extension node writes (C2-X-032): `children` and slots where a renderer of the mode's channel is registered for the node or for an extension node that holds it, the fallback otherwise. A reference link inside a spoiler, or in the slot of a tab, writes the link from source and from a parsed or decoded tree, even when the tree stores it unresolved. A heading that holds a spoiler takes its generated id from the spoiler text (C2-H-143): `# :spoiler[secret]` gets the id `secret`, where 0.2.0 gave `s`.

A stored 0.2.0 tree with empty `children` still decodes; its spoiler renders empty with the renderer registered. Parse the source again, or copy the fallback into `children`. Code that read the spoiler text from `fallback` keeps working.

### `render_tree` and byte input render like `render`

`api::render_tree` and `Carve::render_tree` now flatten the included files of a parsed tree, as `render_tree_with_diagnostics` and `render` already did (carve-rs#5801). In 0.2.0 they wrote each include directive as paragraph text. `api::render` on bytes that are not valid UTF-8 now decodes them as `render_with_diagnostics` does and runs the whole pipeline, so snippet uses and includes expand (carve-rs#5802). In 0.2.0 that path left snippet uses empty.

### Typed nested AST fields in 0.2.1

The generated owned tree no longer exposes `serde_json::Value` for schema-defined metadata, direction, document extensions and resources, include options, or citation locators. Use `api::ast::Metadata`, `Dir`, `Resource`, `Stage`, `IncludeOptions`, `CitationLocator`, and `api::ExtensionDeclaration` when building or editing a document. Host-owned `data` and extension `props` remain open JSON. See `UPGRADING.md` for the field-by-field changes.
