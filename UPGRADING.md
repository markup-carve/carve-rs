# Upgrading to 0.2.1

## Byte ranges and kebab-case codes

Every range of the source is a byte range with `startOffset` and `endOffset`, as positions and diagnostic ranges already were (carve#8042). Resolver causes and the layout `continuationStyle` value are kebab-case.

| Before | After |
|---|---|
| `api::SourceRange` | `api::ByteRange` |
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
