# Upgrading from 0.2.5

## Format calls refuse `includes`

`format`, `formatWithDiagnostics` and `formatSourcePatch` write each include directive back as it stands and read no included file (C2-N-005). They now refuse `includes`: in the options of a JSON request, as the resolver of `api::json::call_with_includes`, and as `FormatOptions::includes`. The error is `CarveOptionError` (`Error::Option` in Rust) with path `/includes` and reason `unread-option`. Previously these calls read the included files and reported what was missing in them.

To find a missing file, pass the resolver to `parseWithDiagnostics` or `lint`:

```rust
// Before: format.includes = Some(includes);
//         let written = host.format_with_diagnostics(source, &format)?;
// After:
let mut lint = carve::api::LintOptions::default();
lint.includes = Some(includes);
let missing = carve::api::lint(source, &lint)?.diagnostics;
let written = host.format_with_diagnostics(source, &carve::api::FormatOptions::default())?;
```

# Upgrading to 0.2.1

## Typed include requests and migration envelopes

An include resolver now receives `Request::options` as `api::ast::IncludeOptions`, with typed `lines`, `region`, `rows`, `cols`, `shift`, and `code` members. Previously it was a `serde_json::Value` object. Code that inspected `request.options["region"]` should use `request.options.region.as_deref()`. `Request::with_options` constructs a request from decoded options.

`MigrationResult::envelope` now exposes its decoded `document`, `ast_version`, and extension declarations through accessors. `json()` remains available for transport. Previously a host had to parse that JSON to inspect these members.

## Layout records and node kinds

`SourceLayout::record()` exposes a typed `LayoutRecord` with `NodeLayout` and `LayoutWrap` entries and enums for encoding, line endings, table source format, continuation style, and attachment. `SourceLayout::from_record` accepts edited typed facts. The JSON boundary remains available through `from_json`, `as_value`, and `to_json`; a malformed unvalidated value has no decoded record and is still refused by the writer. Previously every field required indexing an untyped JSON value.

`TreeChange::node_type` is now `Option<NodeType>` instead of `Option<String>`. Match a variant such as `NodeType::Paragraph`, or compare `kind.as_str()` with a wire spelling. `NodeType` is generated from the pinned AST schema, so it includes every node kind.

## Standard extension names

`Carve::enable_standard` accepts `StandardExtension` variants such as `StandardExtension::Tabs`. The enum is generated from the pinned extension catalog. `LintOptions` exposes `with_standard_extensions` and `standard_extensions` for those variants. Its `extensions` field now holds `Vec<LintExtension>`: use `LintExtension::Standard` for catalog members and `LintExtension::Registered` for host extensions that contribute lint facts. `WriteOptions` and `FormatOptions` use `with_writer_extensions` and `writer_extensions`; `WriterExtension` also represents child names such as `carve.tab` that the writer and formatter accept but the host cannot enable alone. Their `extensions` fields now hold `Vec<WriterExtension>` instead of `Vec<String>`. Use `StandardExtension::Tabs.into()` for a standard bundle or `"carve.tabs".parse::<WriterExtension>()?` when migrating a stored qualified name. An invalid writer name returns `Error::Option` at conversion, before the call. Previously callers could assign bare strings to these fields.

`Carve::enable_standard` now requires `StandardExtension`, so a misspelled catalog name cannot reach the host. Previously `host.enable_standard("carve.tabs", true)?` accepted a string. Use `host.enable_standard(StandardExtension::Tabs, options)?`; for a stored qualified name, parse it with `name.parse::<StandardExtension>()?` first. The parse returns the same option error for an unknown name.

```rust
// 0.2.0: options.extensions = vec!["carve.tabs".into()];
// 0.2.1:
options.extensions = vec![carve::api::StandardExtension::Tabs.into()];
```

## Import and export target options

The flat public `api::ImportOptions` and `export::ExportOptions` are removed. Each import format and export target has one option struct. Shared fields live in `common`. The per-target structs remain `#[non_exhaustive]`; create them with `Default` and set fields. The JSON and CLI boundaries still decode their wire options internally.

| Target | 0.2.0 | 0.2.1 |
| --- | --- | --- |
| HTML import | `ImportOptions::new(ImportFormat::Html)` | `HtmlImportOptions::default()`; HTML budgets, labels and adapter are direct fields |
| Markdown import | `ImportOptions::new(ImportFormat::Markdown)` | `MarkdownImportOptions::default()`; math, dialect and heading IDs are direct fields |
| GFM import | `ImportOptions::new(ImportFormat::Gfm)` | `GfmImportOptions::default()`; Markdown fields are under `markdown` |
| Djot import | `ImportOptions::new(ImportFormat::Djot)` | `DjotImportOptions::default()` |
| BBCode import | `ImportOptions::new(ImportFormat::Bbcode)` | `BbcodeImportOptions::default()` |
| Markdown export | `to_markdown(&tree, &ExportOptions::default())` | `to_markdown(&tree, &MarkdownExportOptions::default())` |
| Plain-text export | `to_plain_text(&tree, &ExportOptions::default())` | `to_plain_text(&tree, &PlainTextExportOptions::default())` |
| ANSI export | `to_ansi(&tree, &ExportOptions::default())` | `to_ansi(&tree, &AnsiExportOptions::default())` |

For shared import loss settings, use `options.common.strict_losses`, `allow_losses`, and `max_losses`. For export, use `options.common.smart_typography`, `quote_glyphs`, `strict_losses`, `url_policy`, `profile`, and `max_losses`. `Carve::write_to` takes the same target-specific export options as the direct export functions. `export::export_to` and the `_with_options` aliases are removed; call the target's direct function.

```rust
let html = "<p>Hello</p>";
// 0.2.0
let mut options = carve::api::ImportOptions::new(carve::api::ImportFormat::Html);
options.list_table = true;
let imported = carve::api::import_document(html, &options)?;
// 0.2.1
let mut options = carve::api::HtmlImportOptions::default();
options.list_table = true;
let imported = carve::api::import_document(html, &options)?;

let mut markdown = carve::export::MarkdownExportOptions::default();
markdown.heading_shift = Some(1);
let exported = carve::export::to_markdown(&imported.tree, &markdown)?;
# Ok::<(), carve::api::Error>(())
```

## Include answers and typed codes

The include resolver answers with a named struct, `include_region` takes options, and two code lists use `DiagnosticCode` (carve#8042). There are no aliases for the old shapes.

| Before | After |
|---|---|
| `Resolver` returns `Ok((text, id))` | returns `Ok(IncludeAnswer::new(text, id))`; read `answer.text` and `answer.id` |
| `SourcePatchDiagnostic::code: String` | `RecordCode`; compare with `RecordCode::Known(DiagnosticCode::...)` or `code.as_str()` |
| `export::EXPORT_LOSS_CODES: &[&str]` | `&[DiagnosticCode]` |
| `include_region(text, name, code: bool)` | `include_region(text, name, &RegionOptions)`; set `options.code` for `@code` markers, as carve-js `includeRegion(text, name, { code })` |
| no typed way from an edited `api::ast::Document` back to a `Tree` | `Tree::try_from_document(&document, &TreeReadOptions)` runs the reader checks of `decode_tree` |

```rust
// 0.2.0
let resolver: Resolver = Arc::new(|request| Ok((read(request.path)?, request.path.to_owned())));

// 0.2.1
let resolver: Resolver =
    Arc::new(|request| Ok(IncludeAnswer::new(read(request.path)?, request.path.to_owned())));
let edited = Tree::try_from_document(&document, &TreeReadOptions::default())?;
```

## Unknown HTML import label keys are refused

HTML import refuses a `labels` key that is neither a core key of `labels` nor a qualified extension name such as `carve.spoilerBlock` (C2-H-125, carve#8076), as carve-js and carve-php do. 0.2.0 ignored it. The error is `Error::Option` naming `labels`, refusal category `usage`; the JSON boundary answers with the same error.

```rust
// 0.2.0: ImportOptions::labels was a map; the misspelled key was ignored and "<p>x</p>" imported as "x\n"
options.labels.insert("tabGroup".into(), "Registerkarten".into());

// 0.2.1: Labels::set refuses the key, and an unqualified key put into `labels.extensions`
// makes import_document return Err(Error::Option { option: "labels", .. }), category "usage"
let mut labels = Labels::default();
labels.set("tabsGroup", "Registerkarten")?; // the core key, spelled as in data/options.json
options.labels = Some(labels);
```

## Removed 0.2.0 API names

The 0.2.0 public API and the current API were compared with rustdoc JSON and `cargo public-api diff`. The table covers removed stable names not listed in the sections below. The 0.1 migration guide describes an earlier boundary and does not replace these steps.

| 0.2.0 | 0.2.1 |
| --- | --- |
| `api::Range` | `api::ByteRange` |
| `api::validate_layout` | Put `SourceLayout::from(value)` in `WriteOptions.layout`; the writer checks the record against the tree. |
| `api::try_render_html_streaming`, `api::stream::try_render_html_streaming`, `api::StreamOutcome`, `api::stream::StreamOutcome` | `api::render` for a complete input, or `api::StreamingSession` for appended input. |
| `api::decode_tree_with`, `api::validate_tree_with`, `api::migrate_tree_with` | `api::decode_tree(json, &read)`, `api::validate_tree(tree, &read)`, `api::migrate_tree(json, &options)`. |
| `api::lint_with_suppressed` | `api::lint(input, &options)?.suppressed_diagnostics`. |
| `api::ImportBudget`, `api::LossOptions` | Set `HtmlImportOptions.max_nodes` and `max_depth`, and the loss fields in `common`. |
| `export::export_with_report` | `export::to_markdown`, `export::to_plain_text` or `export::to_ansi` with the matching target-specific options; each returns `Exported`. |
| `ImportOptions::from_json` | Build the target-specific import options with `Default`; JSON options remain at `api::json::call`. |
| `ExportOptions::from_render` | Build the target-specific export options with `Default`. |
| `Carve::import_document_with`, `import_document_with_budget`, `import_document_with_node_budget`, `import_from`, `import_from_with_heading_ids` | `api::import_document(input, &options)` or `Carve::import_document(input, &options)`; the option type selects the format. Set HTML budgets on `HtmlImportOptions`, or heading IDs on `MarkdownImportOptions` / `GfmImportOptions.markdown`. |
| `Carve::enable_standard_cite_renderer`, `Carve::enable_standard_tabs_renderer` | `Carve::enable_standard` with `StandardOptions`, or register the `citations()` bundle for citations. |
| `api::extension::InsertTransform`, `SetLevelTransform`, `SetValueTransform` | Implement `DocumentTransform` over a typed tree and pass it to `Extension::with_transform`. |
| `api::extensions::fenced_render_name` | Write the qualified name `carve.fencedRender.<word>`. `Claim::name` holds only the word. |
| `api::prosemirror::from_prosemirror_value`, `from_prosemirror_with_report`, `prosemirror_to_carve`, `prosemirror_to_carve_with`, `prosemirror_tree_value`, `to_prosemirror_with` | `from_prosemirror` or `to_prosemirror` with typed editor nodes and `ProseMirrorOptions`. |

Of the old `api::extensions` helper aliases, `DefaultAttributes` is now the struct `DefaultAttributesOptions` and `QuoteCharacters` is `QuoteGlyphs`. `DiagramBuilder`, `Highlighter`, `MathBuilder`, `SemanticKeys` and `UrlGenerator` are structs with the same names: build each with its `new`. The old root `carve::snippet::is_name` helper is an engine internal with no standalone public replacement; use `api::parse` to read source instead.

`api::extensions::SMART_QUOTE_LOCALES` is now `smart_quote_locales()` for locale names and `is_smart_quote_locale_supported()` for membership. `HostFields::apostrophe` is part of `HostFields::quotes: Option<QuoteGlyphs>`; `ExportOptions::apostrophe` is replaced by `CommonExportOptions::quote_glyphs`. The removed root `parse_snapshot`, `parse_snapshot_with_identity`, `reparse`, `TextChange`, `ParserSnapshot`, and `IncrementalParse` names live under `api::incremental` with the `unstable-incremental` feature. Use `parse_snapshot_with_prior_tree` for prior node identity. The removed root `try_migrate_markdown_for_directory` helpers are replaced by `carve import --from gfm --directory` for directory migration.

Match `Error::Export` instead of `Error::ExportCapped`, and `Error::ImportLimit { option: ImportLimitOption::MaxDepth, .. }` instead of `Error::ImportDepthLimit`. Use `error.category().status()` instead of `Error::status()`. `Error::path()` now borrows its result as `Option<&str>`; call `map(str::to_owned)` if the caller needs an owned string.

Extension render callbacks now receive typed nodes and return `Output`. Replace `RenderContext::render_blocks` and `render_inlines` with `blocks` and `inlines`, `label` with `labels`, and the old string escaping helpers with typed `Element` and `Attribute` values. `RenderContext::block_depth` stays. `options` has no direct accessor; use the focused `mode`, `profile`, `url_policy`, and `source_lines` accessors for render settings.

`RenderContext::block` is no longer a public flag; inspect the typed node the callback receives. The field `captioned` is now the method `captioned()`. `Matcher` fields `extension`, `form`, and `name` have same-named accessors; create a matcher with `Matcher::new` instead of setting its `claimer` field. A claim callback returns `Claimed` rather than raw JSON.

The `unstable-incremental` feature has no stable API promise. `ParserSnapshot` and `IncrementalParse` are in `api::incremental`. `IncrementalParseError` is now `api::Error`, and `NodeIdentity` is gone: node identity is the core `id` that `parse_snapshot_with_prior_tree` carries.

## Typed sidecars and patch operations

`TreeReadOptions::annotations` takes `Option<&AnnotationRanges>` instead of `Option<&serde_json::Value>`. Build records with `AnnotationRanges::new`, `AnnotationRange::new`, and `AnnotationEndpoint::new`, or use `AnnotationRanges::from_value` at a JSON boundary. The reader still checks C2-A-203 bindings and offsets.

`JsonPatch::operations()` returns `&[PatchOperation]`, and `JsonPatch::from` takes `Vec<PatchOperation>` instead of `Vec<serde_json::Value>`. The six RFC 6902 operations are enum variants; their arbitrary `value` fields use `JsonPayload`. Add a wildcard arm when matching the non-exhaustive enum. Use `JsonPatch::from_value` or `from_json` for a wire patch. Its serialized JSON form is unchanged.

`JsonPatch::from_value`, `JsonPatch::from_json`, `TryFrom<Value>` and `Deserialize` now reject a malformed operation while they build the patch, with `Error::Patch` at the operation's path. In 0.2.0 they accepted any JSON list, and `apply_patch` rejected the operation later.

```rust
let patch = JsonPatch::from_value(json!([{"op": "bogus", "path": ""}]));
// 0.2.0: Ok(..); apply_patch then failed on the operation.
// 0.2.1: Err(Error::Patch { .. }) with path "/0/op".
```

## Parse and render options, result names

`parse` takes its own options, and the option and result types carry the carve-js names (carve#8042). There are no aliases for the old names.

| Before | After |
|---|---|
| `api::Options` | `api::RenderOptions` |
| `api::parse(input, &Options)`, `parse_with_diagnostics`, `parse_with_layout`, `Carve::parse`, `Carve::parse_with_diagnostics`, `SourceSnapshot::parse` | the same calls with `&ParseOptions` (`positions`, `heading_ids`, `includes`, `profile`) |
| `Options::positions` | `ParseOptions::positions`; `RenderOptions::parse_options()` gives the parse settings of a render |
| `StreamingSession::new(Options)` | `StreamingSession::new(StreamingOptions { render, positions })`; `StreamingOptions::from(render_options)` keeps positions |
| `TablePreservationOptions::parse: Option<&Options>` | `Option<&ParseOptions>` |
| `Parsed`, `ParsedLayout`, `Rendered`, `Migrated`, `Linted` | `ParseResult`, `LayoutResult`, `RenderResult`, `MigrationResult`, `LintResult` |
| `Written { output, diagnostics }` and its `From` conversions to and from `WriteResult` | `WriterResult { output, diagnostics }`; `WriteResult { source, diagnostics }` stays the result of `write_with_diagnostics` and `format_with_diagnostics` |
| `api::lint(&prepared, &options)` (the options were ignored), `LintArgument` | `prepared.lint()`; `api::lint` takes a source only |
| `Options::labels: BTreeMap<String, String>` | `RenderOptions::labels: Labels`, one field per core key (`labels.endnotes`), qualified extension keys in `labels.extensions`; `Labels::get` and `Labels::set` take the option spelling |
| `ImportOptions::labels: BTreeMap<String, String>` | `HtmlImportOptions::labels: Option<Labels>` |
| `RenderContext::labels() -> &BTreeMap<String, String>` | `-> &Labels` |
| `HeadingIds::from_name`, `Profile::from_name`, `SoftBreak::from_name`, `Target::from_name`, `ImportAdapter::from_name`, `TabsMode::from_name`, `CitationMode::from_name`, `RuleSetting::from_name`, `Platform::from_name` | `"ascii".parse::<HeadingIds>()` (`FromStr`, error `Error::Option`) |
| `Profile::name()`, `Target::name()`, `ImportAdapter::name()` | `as_str()`; every one of these enums, and `Mode`, also has `Display` |
| `MergeResult`, `Abbreviations` matched exhaustively | add a wildcard arm: both are `#[non_exhaustive]` |

```rust
// 0.2.0
let opts = Options::default();
let tree = api::parse(source, &opts)?;
let html = api::render_tree(&tree, &opts)?;
let found = api::lint(&prepared, &LintOptions::default())?;

// 0.2.1
let tree = api::parse(source, &ParseOptions::default())?;
let html = api::render_tree(&tree, &RenderOptions::default())?;
let found = prepared.lint();
```

A misspelled core label is an option error: `labels.set("endnote", "Notes")` and the JSON option `{"labels": {"endnote": "Notes"}}` are refused, while `labels.set("carve.spoilerBlock", "Hidden")` is accepted.

Before, the parse path built render defaults while converting `ParseOptions`, including 15 owned label strings and the URL deny list. These could allocate when the compiler could not eliminate them. After, parse uses empty internal labels and URL policy. `RenderOptions::default()` still supplies both defaults when rendering. Callers need no code change.

## Byte ranges and kebab-case codes

Every range of the source is a byte range with `startOffset` and `endOffset`, as positions and diagnostic ranges already were (carve#8042). Resolver causes and the layout `continuationStyle` value are kebab-case.

| Before | After |
|---|---|
| `api::Range` | `api::ByteRange` |
| `SourceEdit { start_byte, end_byte, .. }` | `SourceEdit { start_offset, end_offset, .. }` |
| `SourcePatchDiagnostic { start_byte, end_byte, .. }` | `SourcePatchDiagnostic { start_offset, end_offset, .. }` |
| Source patch JSON `"startByte"`, `"endByte"` | `"startOffset"`, `"endOffset"` |
| Layout entry JSON `"startByte"`, `"endByte"` | `"startOffset"`, `"endOffset"` |
| `continuationStyle: "marker_line"` | `"marker-line"` |
| `Cause::name()`: `not_found`, `outside_root`, `non_text` | `not-found`, `outside-root`, `non-text` |

A version 2 patch or layout written with the old field names is refused by the readers; regenerate it.

Labels: a qualified extension key such as `carve.spoilerBlock` is accepted in `labels`. The block spoiler reads `carve.spoilerBlock` and the details block `carve.details`, as in carve-js; the unqualified `spoiler` and `details` keys are no longer read.

## ProseMirror bridge

The bridge now uses typed editor nodes and owned Carve AST nodes in mapping callbacks. Existing mapping entries remain `Declared` or `Callback`; update the callback parameters and return types.

| Before | After |
| --- | --- |
| `to_prosemirror(&carve, &tree, &options)` | `to_prosemirror(&tree, &options)` |
| `ProseMirrorDoc.doc: serde_json::Value` | `ProseMirrorDoc.doc: PmNode`; use `.json()` at the editor boundary |
| `ToTree: Fn(&Value, &mut dyn Context) -> Result<Value, ProseMirrorError>` | `ToTree: Fn(&PmNode, &mut dyn Context<Input = PmNode, Output = ast::Node>) -> Result<ast::Node, Error>` |
| `FromTree: Fn(&Value, &mut dyn Context) -> Result<Option<Value>, ProseMirrorError>` | `FromTree: Fn(&ast::Node, &mut dyn Context<Input = ast::Node, Output = PmNode>) -> Result<Option<PmNode>, Error>` |
| `Context::blocks(&Value)` and `inlines(&Value)` | Pass a slice of typed children and receive typed children |
| `Position::{Block, Inline}` | `Placement::{Block, Inline}` |
| `ProseMirrorError::{Document, Mapping, Carve}` | `api::Error::ProseMirror { pointer, reason, message }` for bridge refusals; engine errors keep their existing `api::Error` variant |
| `from_prosemirror_unchecked(&carve, doc, &options)` | `from_prosemirror(&carve, doc, &options)?.tree` returns the checked tree |

Mapping entries now have `ignored_attributes`. Set it to the names of editor attributes your mapping leaves out. The import report lists these attributes in `ignored`. Declared entries still use `attributes` for values they preserve. A name cannot appear in both lists.

The fields formerly written directly in `MappingEntry::Declared { ... }` and `MappingEntry::Callback { ... }` now belong to the typed `Declared` and `Callback` records: construct `MappingEntry::Declared(Declared { ... })` or `MappingEntry::Callback(Callback { ... })`.

Bridge refusals carry a reason and category: invalid editor input uses `invalid-document` and `import-input-invalid`; invalid mappings use `invalid-mapping` and `usage`; refusals while rendering a Carve tree use `render-refused` and `render-loss`.

The default kit mapping handles Tiptap `strike` and `link` marks. Nested instances of one mark type use one editor mark on each text range. Review custom callbacks that relied on duplicate marks: the editor document now carries one mark of each type per range.

## Typed AST fields

The public `api::ast` node structs now type the fields that the AST schema defines. Code that constructs or edits these fields must use the named types. AST JSON and `api::encode_tree` output are unchanged.

| Before | After |
|---|---|
| `node.metadata: Option<Box<serde_json::Value>>` | `Option<Box<api::ast::Metadata>>`; use `MetadataValue` for custom fields |
| `node.dir: Option<Box<Str>>` | `Option<Box<api::ast::Dir>>` with `Ltr`, `Rtl`, or `Auto` |
| `document.extensions: Option<serde_json::Value>` | `Option<Vec<api::ExtensionDeclaration>>` |
| `document.resources: Option<serde_json::Value>` | `Option<Vec<api::ast::Resource>>` |
| `document.stages: Option<Vec<String>>` | `Option<Vec<api::ast::Stage>>` |
| `include.options: Option<serde_json::Value>` | `Option<api::ast::IncludeOptions>` |
| `citation.locator: Option<serde_json::Value>` | `Option<api::ast::CitationLocator>` |

For example, set `node.dir = Some(Box::new(api::ast::Dir::Rtl))` in place of `Some(Box::new("rtl".into()))`. Use `api::decode_tree` and `api::encode_tree` for the JSON boundary.

HTML import now offers `alignmentClasses` in JSON and `HtmlImportOptions::alignment_classes` in Rust. It maps effective left, center, or right text alignment to caller-supplied classes; the default empty map preserves existing 0.2 output (C2-M-121).
