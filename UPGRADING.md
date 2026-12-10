# Upgrading to 0.2.1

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
