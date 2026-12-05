//! The public library of the Carve 0.2 engine: the calls of `tooling.md`
//! (C2-T-005) in Rust spelling (C2-T-001). This module is the whole contract;
//! the other modules of the crate are engine internals.
//!
//! ```
//! use carve::api::{self, Options};
//!
//! let html = api::render("Hello *world*", &Options::default())?;
//! assert_eq!(html, "<p>Hello <strong>world</strong></p>");
//!
//! let tree = api::parse("Hello", &Options::default())?;
//! let encoded = api::encode_tree(&tree);
//! let value: serde_json::Value = serde_json::from_str(&encoded).unwrap();
//! assert_eq!(encoded, value.to_string()); // C2-A-217: canonical sorted members.
//! # Ok::<(), api::Error>(())
//! ```
//!
//! | `tooling.md` call | Rust |
//! |---|---|
//! | `parse` | [`parse`], [`Carve::parse`] |
//! | `parseWithDiagnostics` | [`parse_with_diagnostics`] |
//! | `parseWithLayout` | [`parse_with_layout`] |
//! | `render` | [`render`], [`render_tree`] |
//! | `renderWithDiagnostics` | [`render_with_diagnostics`], [`render_tree_with_diagnostics`] |
//! | `format`, `formatWithDiagnostics` | [`Carve::format`], [`Carve::format_with_diagnostics`] |
//! | `write`, `writeWithDiagnostics` | [`Carve::write`], [`Carve::write_with_diagnostics`], [`Carve::write_to`] |
//! | `prepareLint`, `lint` | [`prepare_lint`], [`lint`] |
//! | `importDocument` | [`import_document`] |
//! | `includeDependencies` | [`include_dependencies`] |
//! | `encodeTree`, `encodeEnvelope` | [`encode_tree`], [`encode_tree_with`], [`encode_envelope`] |
//! | `decodeTree`, `validateTree` | [`decode_tree`], [`validate_tree`] |
//! | `migrateTree` | [`migrate_tree`], [`migrate_tree_with`] |
//! | `diffTree`, `applyPatch` | [`diff_tree`], [`apply_patch`] |
//! | `renderDiff` | [`render_diff`], [`Carve::render_diff`] |
//! | `sourceFingerprint`, `treeFingerprint` | [`source_fingerprint`], [`tree_fingerprint`] |
//! | `headingId` | [`heading_id`] |
//! | `positionOf` | [`position_of`] (C2-T-041) |
//! | `VERSION`, `SPEC_VERSION`, `NODE_TYPES` | [`VERSION`], [`SPEC_VERSION`], [`NODE_TYPES`] |

mod error;
pub mod extension;
pub mod extensions;
mod gfm;
mod host_identity;
mod hub;
mod img_fence;
mod import;
pub mod incremental;
mod info;
pub mod json;
pub(crate) mod layout;
mod migrate;
mod options;
mod patch;
pub mod prosemirror;
mod record;
mod record_code;
mod record_codes;
mod render_diff;
pub(crate) mod render_view;
pub use render_diff::render_diff;
pub use render_view::render_view;
pub(crate) mod standard;
pub mod stream;
pub mod streaming;
pub mod writer;

pub use crate::ast::owned::Document;

/// The node types of the owned 2.0 tree (`ast.md`), generated from
/// `data/ast-schema.json`.
pub mod ast {
    /// A borrowed arena node supplied to a typed extension renderer.
    pub use crate::ast::Node as ArenaNode;
    pub use crate::ast::Pos;
    pub use crate::ast::owned::*;
    pub use crate::ast::{
        AdmonitionKind, CitationMode, CommentForm, DirectiveKind, DirectiveTocTarget, ImageRefForm,
        ImageTargetKind, LinkRefForm, LinkTargetKind, ListSpacing, ParagraphRole,
        SmartPunctuationKind, SnippetUseMode, TableCellAlign, TableCellScope, TableCellSpan,
        TableCellValign, TableColumnAlign, TableColumnResolvedAlign, TableColumnResolvedValign,
        TableColumnValign, XrefDisplay, XrefNamespace,
    };
}
pub use crate::include::{Cause, Dependency, Includes, Request, Resolver};
pub use crate::lint::LintOptions;
pub use crate::options::{HeadingIds, Mode, Options, Profile, Social, SoftBreak, UrlPolicy};
pub use error::Error;
pub use extension::{
    Channel, DocumentTransform, Extension, ExtensionDeclaration, RenderContext, Renderer,
};
pub use hub::ImportFormat;
pub use import::{
    ImportAdapter, ImportBudget, ImportOptions, Imported, LossOptions, import_document,
    try_migrate_markdown_for_directory, try_migrate_markdown_for_directory_with_destinations,
};
pub use incremental::{
    IncrementalParse, IncrementalParseError, NodeIdentity, NodeIdentityEntry, ParserSnapshot,
    TextChange, parse_snapshot, parse_snapshot_with_identity, parse_snapshot_with_prior_tree,
    reparse,
};
pub use info::{
    NODE_TYPES, NodeTypes, Position, SPEC_VERSION, SpecVersion, VERSION, heading_id, position_of,
};
pub use migrate::{MigrateOptions, Migrated, migrate_tree_with};
pub use patch::{apply_patch, diff_tree, source_fingerprint, tree_fingerprint};
pub use record::{Assessment, Entry, IncludedBy, Range};
pub use record::{Confidence, DiagnosticChannel, Fidelity, Severity};
pub use record_code::RecordCode;
pub use record_codes::DiagnosticCode;
pub use stream::{StreamOutcome, try_render_html_streaming};
pub use streaming::{StreamingSession, StreamingSnapshot};
pub use writer::{CarveWriter, HtmlWriter, WriteOptions, Writer, Writers, Written};

#[cfg(test)]
mod imported_tree_tests {
    use super::{Error, Tree};

    #[test]
    fn malformed_imported_tree_is_an_error() {
        for n in 0..256 {
            let invalid_children = [
                serde_json::json!(format!("not an array {n}")),
                serde_json::json!(n),
                serde_json::json!(n % 2 == 0),
                serde_json::json!({"value": n}),
            ];
            for children in invalid_children {
                let value = serde_json::json!({
                    "type": "document",
                    "astVersion": "2.0",
                    "children": children
                });
                let result = Tree::trusted_imported_value(value.into());
                assert!(matches!(result, Err(Error::Tree(_))));
            }
        }
    }
}

use crate::Arena;
use serde_json::Value;

/// Carve source as text or as bytes. Bytes are never refused for their
/// encoding: malformed UTF-8 is replaced and offsets count the input bytes
/// (C2-B-218).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Input<'a> {
    /// Selects the `Text` form.
    Text(&'a str),
    /// Selects the `Bytes` form.
    Bytes(&'a [u8]),
}

/// Source facts available to a render from text, absent for a supplied tree.
#[derive(Clone, Copy)]
struct RenderInput<'a> {
    shift_override: Option<&'a crate::heading_shift::Found>,
    source: Option<&'a str>,
}

impl<'a> From<&'a str> for Input<'a> {
    fn from(s: &'a str) -> Self {
        Self::Text(s)
    }
}

impl<'a> From<&'a String> for Input<'a> {
    fn from(s: &'a String) -> Self {
        Self::Text(s)
    }
}

impl<'a> From<&'a [u8]> for Input<'a> {
    fn from(b: &'a [u8]) -> Self {
        Self::Bytes(b)
    }
}

impl<'a> From<&'a Vec<u8>> for Input<'a> {
    fn from(b: &'a Vec<u8>) -> Self {
        Self::Bytes(b)
    }
}

impl Input<'_> {
    fn len(&self) -> usize {
        match self {
            Self::Text(s) => s.len(),
            Self::Bytes(b) => b.len(),
        }
    }

    /// The text of the input; malformed UTF-8 is replaced.
    fn text(&self) -> std::borrow::Cow<'_, str> {
        match self {
            Self::Text(s) => std::borrow::Cow::Borrowed(s),
            // `from_utf8` checks a word at a time; the lossy reader goes byte by byte.
            Self::Bytes(b) => std::str::from_utf8(b)
                .map_or_else(|_| String::from_utf8_lossy(b), std::borrow::Cow::Borrowed),
        }
    }

    /// C2-B-218: moves the ranges of entries found in [`Input::text`] back
    /// to offsets of the input bytes.
    fn remap(&self, entries: &mut [Entry]) {
        let Self::Bytes(bytes) = self else { return };
        if std::str::from_utf8(bytes).is_ok() {
            return;
        }
        // (offset in the replaced text, offset in the input) at each chunk start
        let mut marks = Vec::new();
        let (mut text, mut raw) = (0usize, 0usize);
        for chunk in bytes.utf8_chunks() {
            marks.push((text, raw));
            text += chunk.valid().len();
            raw += chunk.valid().len();
            if !chunk.invalid().is_empty() {
                marks.push((text, raw));
                text += '\u{FFFD}'.len_utf8();
                raw += chunk.invalid().len();
            }
        }
        marks.push((text, raw));
        let map = |at: usize| {
            let i = marks.partition_point(|m| m.0 <= at).saturating_sub(1);
            marks.get(i).map_or(at, |&(t, r)| {
                let next = marks.get(i + 1).map_or(usize::MAX, |m| m.1);
                (r + (at - t)).min(next)
            })
        };
        for range in entries.iter_mut().filter_map(|e| e.range.as_mut()) {
            range.start_offset = map(range.start_offset);
            range.end_offset = map(range.end_offset);
        }
    }
}

/// A resolved 2.0 tree that passed the reader checks (C2-A-188), with its
/// JSON wire form.
#[derive(Debug, Clone)]
pub struct Tree {
    document: Lazy,
    /// Built on first use from `document` where the parse did not give it.
    json: std::sync::OnceLock<String>,
    /// False only for the text of a decoded tree, whose key order and
    /// spacing are the caller's.
    canonical: bool,
    top: Option<String>,
    sources: std::collections::HashMap<String, String>,
    /// The `headingIds` value this engine's parse resolved the tree with,
    /// which its generated ids carry; a decoded tree has none (carve#7175).
    heading_ids: Option<crate::options::HeadingIds>,
    /// The UTF-8 length of the JSON text a decoded tree was read from: its
    /// claimed source length cannot scale a render budget past it (C2-H-201).
    json_source_len: Option<usize>,
}

/// Root counts of a [`Tree`] for logging, from [`Tree::summary`]. Its size and
/// its `Debug` output stay fixed however deep the tree is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct TreeSummary {
    /// Direct children of the document; descendants are not counted.
    pub root_blocks: usize,
    /// Direct `footnote` children of the document.
    pub footnote_definitions: usize,
    /// Direct `frontmatter` children of the document.
    pub frontmatter_blocks: usize,
    /// The recorded `srcByteLength`, zero for a tree without one.
    pub source_bytes: usize,
}

/// The owned AST, placed in the public slot on first use after an import.
#[derive(Debug)]
struct Lazy {
    document: std::sync::OnceLock<Document>,
    /// Validated during import; moved to `document` on first access.
    pending: std::sync::Mutex<Document>,
}

impl Clone for Lazy {
    fn clone(&self) -> Self {
        Self {
            document: self.document.clone(),
            pending: std::sync::Mutex::new(
                self.pending
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .clone(),
            ),
        }
    }
}

impl From<Document> for Lazy {
    fn from(document: Document) -> Self {
        Self {
            document: document.into(),
            pending: std::sync::Mutex::new(Document::default()),
        }
    }
}

impl Lazy {
    fn imported(document: Document) -> Self {
        Self {
            document: std::sync::OnceLock::new(),
            pending: std::sync::Mutex::new(document),
        }
    }

    fn get(&self) -> &Document {
        self.document.get_or_init(|| {
            std::mem::take(
                &mut *self
                    .pending
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner),
            )
        })
    }

    fn take(&mut self) -> Document {
        self.document.take().unwrap_or_else(|| {
            std::mem::take(
                self.pending
                    .get_mut()
                    .unwrap_or_else(std::sync::PoisonError::into_inner),
            )
        })
    }

    fn with_mut<R>(&mut self, f: impl FnOnce(&mut Document) -> R) -> R {
        let mut document = self.take();
        let out = f(&mut document);
        *self = document.into();
        out
    }
}

impl Tree {
    /// The owned AST of the tree.
    #[must_use]
    pub fn document(&self) -> &Document {
        self.document.get()
    }

    /// Counts the root collections without walking descendants or reading
    /// node content; log this instead of the recursive `Debug` of the tree.
    #[must_use]
    pub fn summary(&self) -> TreeSummary {
        let doc = self.document();
        let (mut footnote_definitions, mut frontmatter_blocks) = (0, 0);
        for node in &doc.children {
            match node {
                crate::ast::owned::Node::Footnote(_) => footnote_definitions += 1,
                crate::ast::owned::Node::Frontmatter(_) => frontmatter_blocks += 1,
                _ => {}
            }
        }
        TreeSummary {
            root_blocks: doc.children.len(),
            footnote_definitions,
            frontmatter_blocks,
            source_bytes: doc
                .src_byte_length
                .and_then(|n| usize::try_from(n).ok())
                .unwrap_or(0),
        }
    }

    /// The JSON wire form of the tree.
    pub(crate) fn json(&self) -> &str {
        self.json.get_or_init(|| crate::owned_json(self.document()))
    }

    /// The wire form as a JSON value, without a round trip through text
    /// where the wire form was not built yet.
    pub(crate) fn value(&self) -> Result<Value, Error> {
        if let Some(json) = self.json.get() {
            return writer::tree_value(json);
        }
        let mut value = serde_json::to_value(self.document()).map_err(|e| Error::Write {
            target: "carve".into(),
            message: e.to_string(),
            diagnostics: Vec::new(),
        })?;
        if let Some(map) = value.as_object_mut() {
            map.insert("type".into(), "document".into());
        }
        Ok(value)
    }

    /// A tree of the engine's own parse, whose wire form is the owned
    /// tree's encoding unless the parse gave one.
    fn parsed(
        document: Document,
        json: Option<String>,
        top: Option<String>,
        sources: std::collections::HashMap<String, String>,
        heading_ids: crate::options::HeadingIds,
    ) -> Self {
        Self {
            document: document.into(),
            json: json.map_or_else(std::sync::OnceLock::new, std::sync::OnceLock::from),
            canonical: true,
            top,
            sources,
            heading_ids: Some(heading_ids),
            json_source_len: None,
        }
    }

    /// The `headingIds` value the engine's own parse resolved this tree with.
    pub(crate) const fn resolved_heading_ids(&self) -> Option<crate::options::HeadingIds> {
        self.heading_ids
    }

    /// See [`Tree::json_source_len`](Tree).
    pub(crate) const fn json_source_len(&self) -> Option<usize> {
        self.json_source_len
    }

    /// The id of the top-level document, which [`include_dependencies`]
    /// gives as `from` of a top-level include. [`parse`] takes it from
    /// `Includes::file`; a decoded tree has none until it is set here.
    pub fn set_file(&mut self, file: Option<String>) {
        self.top = file;
    }

    /// Takes the owned AST.
    #[must_use]
    pub fn into_document(mut self) -> Document {
        self.document.take()
    }

    /// Reads JSON text; a bare tree keeps the text as its wire form, an
    /// envelope keeps its `document` with the envelope's declarations lifted.
    fn read(json: &str, top: Option<String>) -> Result<Self, Error> {
        let (document, wire) = crate::reader::read_tree_json(json)?.into_parts();
        // C2-A-044: a NUL escape keeps the replaced wire form, not the input text.
        let nul = json.contains("\\u0000");
        let value = if nul {
            Ok(wire)
        } else {
            crate::api::deep_json(json)
        };
        let (bare, canonical) = match value {
            Ok(Value::Object(mut envelope)) if envelope.contains_key("document") => (
                envelope
                    .remove("document")
                    .map_or_else(String::new, |mut d| {
                        crate::reader::lift_envelope_declarations(
                            &mut d,
                            envelope.get("extensions"),
                        );
                        crate::tree_number::to_string(&d)
                    }),
                true,
            ),
            Ok(value) if nul => (crate::tree_number::to_string(&value), false),
            _ => (json.trim().to_string(), false),
        };
        Ok(Self {
            document: document.into(),
            json: bare.into(),
            canonical,
            top,
            sources: std::collections::HashMap::new(),
            heading_ids: None,
            json_source_len: Some(json.len()),
        })
    }

    pub(crate) fn from_value(value: &Value) -> Result<Self, Error> {
        Self::read(&value.to_string(), None)
    }

    /// A tree the engine built from checked parts, decoded without the
    /// reader checks, which cost far more than the parse (carve-rs#4336).
    pub(crate) fn trusted(value: Value, top: Option<String>) -> Result<Self, Error> {
        Self::trusted_inner(value, top, true)
    }

    /// [`Tree::trusted`] for a view only the next transform or the renderer
    /// reads: the wire form is encoded from the owned tree if a caller asks.
    pub(crate) fn trusted_view(value: Value, top: Option<String>) -> Result<Self, Error> {
        Self::trusted_inner(value, top, false)
    }

    /// The importer's schema fields are decoded before import can succeed.
    /// The owned tree moves to its public slot, and its wire form is encoded,
    /// only when a caller first requests them.
    pub(crate) fn trusted_imported_value(
        mut value: crate::import::value::Value,
    ) -> Result<Self, Error> {
        if let Some(map) = value.as_object_mut() {
            map.remove("type");
        }
        let document = crate::import::value::decode_document(value).map_err(|e| {
            Error::Tree(crate::reader::TreeError::Decode {
                path: String::new(),
                reason: e.to_string(),
            })
        })?;
        Ok(Self::imported(document))
    }

    fn imported(document: Document) -> Self {
        Self {
            document: Lazy::imported(document),
            json: std::sync::OnceLock::new(),
            canonical: true,
            top: None,
            sources: std::collections::HashMap::new(),
            heading_ids: None,
            json_source_len: None,
        }
    }

    fn trusted_inner(
        mut value: Value,
        top: Option<String>,
        keep_wire: bool,
    ) -> Result<Self, Error> {
        let json = keep_wire.then(|| crate::tree_number::to_string(&value));
        if let Some(map) = value.as_object_mut() {
            map.remove("type");
        }
        let document: Document = serde_json::from_value(value).map_err(|e| {
            Error::Tree(crate::reader::TreeError::Decode {
                path: String::new(),
                reason: e.to_string(),
            })
        })?;
        Ok(Self {
            document: Lazy::from(document),
            json: json.map_or_else(std::sync::OnceLock::new, std::sync::OnceLock::from),
            canonical: true,
            top,
            sources: std::collections::HashMap::new(),
            heading_ids: None,
            json_source_len: None,
        })
    }

    /// Rebuild the wire form after an engine transform changed the owned AST.
    /// The host needs the tree as an AST for rendering and as canonical JSON
    /// for the public boundary; this avoids decoding that JSON back to an AST.
    pub(crate) fn from_owned(document: Document, top: Option<String>) -> Result<Self, Error> {
        let mut value =
            serde_json::to_value(&document).map_err(|e| Error::option("tree", e.to_string()))?;
        if let Some(map) = value.as_object_mut() {
            map.insert("type".into(), "document".into());
        }
        Ok(Self {
            document: document.into(),
            json: crate::tree_number::to_string(&value).into(),
            canonical: true,
            top,
            sources: std::collections::HashMap::new(),
            heading_ids: None,
            json_source_len: None,
        })
    }

    /// A view of an engine-built owned tree whose wire form is encoded only
    /// if a transform asks for it.
    pub(crate) fn lazy_view(document: Document, top: Option<String>) -> Self {
        Self {
            document: document.into(),
            json: std::sync::OnceLock::new(),
            canonical: true,
            top,
            sources: std::collections::HashMap::new(),
            heading_ids: None,
            json_source_len: None,
        }
    }

    /// An internal render view. Only the renderer reads this tree; it is not
    /// returned by a public tree call and therefore needs no wire encoding.
    fn render_view(document: Document, top: Option<String>) -> Self {
        Self {
            document: document.into(),
            json: String::new().into(),
            canonical: true,
            top,
            sources: std::collections::HashMap::new(),
            heading_ids: None,
            json_source_len: None,
        }
    }
}

/// How [`encode_tree_with`] writes a tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct EncodeOptions {
    /// Writes `pos` on the nodes; on by default.
    pub positions: bool,
}

impl Default for EncodeOptions {
    fn default() -> Self {
        Self { positions: true }
    }
}

/// A tree with the record of its parse (C2-A-172, C2-T-024).
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct Parsed {
    /// The resulting typed document tree.
    pub tree: Tree,
    /// Diagnostics emitted by this operation.
    pub diagnostics: Vec<Entry>,
    /// The number of diagnostics omitted by the configured cap.
    pub suppressed_diagnostics: usize,
}

/// An owned document, parse record, and lint facts prepared with one set of
/// lint options (C2-T-005). Pass a reference to [`lint`] to read its record.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct PreparedLint {
    document: Tree,
    parse_record: Vec<Entry>,
    options: LintOptions,
    lint_record: Vec<Entry>,
    suppressed_diagnostics: usize,
}

impl PreparedLint {
    /// The resolved document prepared for lint.
    #[must_use]
    pub fn document(&self) -> &Tree {
        &self.document
    }

    /// The parse channel record retained with the document.
    #[must_use]
    pub fn parse_record(&self) -> &[Entry] {
        &self.parse_record
    }

    /// The lint options captured at preparation.
    #[must_use]
    pub fn options(&self) -> &LintOptions {
        &self.options
    }
}

/// A parsed tree and its version-2 source-layout sidecar (C2-A-003).
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct ParsedLayout {
    /// The resulting typed document tree.
    pub tree: Tree,
    /// Diagnostics emitted by this operation.
    pub diagnostics: Vec<Entry>,
    /// The number of diagnostics omitted by the configured cap.
    pub suppressed_diagnostics: usize,
    /// The source-layout sidecar for this tree.
    pub layout: Value,
}

/// HTML with the record of its parse and render (C2-A-172, C2-H-130).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Rendered {
    /// The rendered HTML.
    pub html: String,
    /// Diagnostics emitted by this operation.
    pub diagnostics: Vec<Entry>,
    /// The number of diagnostics omitted by the configured cap.
    pub suppressed_diagnostics: usize,
}

/// A host: the registered writers and, provisionally, extensions. The free
/// functions of this module are the calls of `Carve::default()`.
#[derive(Debug, Clone, Default)]
pub struct Carve {
    writers: Writers,
    extensions: extension::Registry,
    standard: standard::Standard,
    matchers: extensions::Matchers,
    host: extensions::HostFields,
    /// `host`'s quote glyphs with the apostrophe resolved.
    quote_glyphs: Option<crate::resolve::plain::QuoteGlyphs>,
    /// Each extension `enable_standard` registered, with the name that brought it.
    brought: Vec<(String, String)>,
    /// Escape opaque host output while rendering an old-only diff fragment.
    diff_inert_renderer: bool,
}

/// Claims change heading plain text and can invalidate resolved references.
fn re_resolve_claimed(tree: &mut Tree, opts: &Options) -> Result<(), Error> {
    let arena = crate::Arena::new();
    let mut doc = tree.document.take().in_arena(&arena);
    let _ = crate::resolve_tree_unflattened(&mut doc, opts, &arena);
    let top = tree.top.take();
    *tree = Tree::from_owned(doc.owned(), top)?;
    Ok(())
}

/// Give document transforms the same written quote glyphs as the HTML renderer.
/// A transform may derive accessible text before the renderer sees the tree.
fn render_quote_view(
    mut tree: Tree,
    quotes: &crate::resolve::plain::QuoteGlyphs,
) -> Result<Tree, Error> {
    fn visit(value: &mut Value, quotes: &crate::resolve::plain::QuoteGlyphs, depth: usize) {
        if depth > crate::resolve::WALK_CAP {
            return;
        }
        match value {
            Value::Array(items) => {
                for item in items {
                    visit(item, quotes, depth + 1);
                }
            }
            Value::Object(map) => {
                if map.get("type").and_then(Value::as_str) == Some("smart_punctuation") {
                    let kind = map
                        .get("kind")
                        .and_then(Value::as_str)
                        .and_then(crate::ast::SmartPunctuationKind::from_name);
                    let glyph = map.get("glyph").and_then(Value::as_str);
                    if let (Some(kind), Some(glyph)) = (kind, glyph) {
                        let written = crate::resolve::plain::quote_glyph(kind, glyph, Some(quotes));
                        if written != glyph {
                            map.insert("glyph".into(), Value::String(written.to_string()));
                        }
                    }
                }
                for child in map.values_mut() {
                    visit(child, quotes, depth + 1);
                }
            }
            _ => {}
        }
    }
    let mut value = tree.value()?;
    visit(&mut value, quotes, 0);
    let mut view = Tree::trusted_view(value, tree.top.take())?;
    view.sources = std::mem::take(&mut tree.sources);
    Ok(view)
}

fn claim_opener(
    sources: &std::collections::HashMap<String, String>,
    input: Input<'_>,
    file: Option<&str>,
    at: usize,
) -> Option<String> {
    match file {
        Some(id) => sources
            .get(id)
            .and_then(|source| standard::opener_name(source, at)),
        None => match input {
            Input::Text(s) => standard::opener_name(s, at),
            Input::Bytes(b) => {
                let line = b
                    .get(at..)?
                    .split(|&c| c == b'\n')
                    .map(String::from_utf8_lossy)
                    .find(|l| !standard::is_attribute_line(l))?;
                standard::opener_name(&line, 0)
            }
        },
    }
}

impl Carve {
    /// A host with the built-in writers.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The writer registry.
    #[must_use]
    pub fn writers(&self) -> &Writers {
        &self.writers
    }

    /// Whether this host has registered the named qualified extension.
    #[must_use]
    pub fn has_extension(&self, name: &str) -> bool {
        self.extensions.declaration(name).is_some()
    }

    /// Adds a writer; see [`Writers::register`].
    ///
    /// # Errors
    ///
    /// [`Error::Option`] when the target is already registered.
    pub fn register_writer(&mut self, writer: std::sync::Arc<dyn Writer>) -> Result<(), Error> {
        self.writers.register(writer)
    }

    /// PROVISIONAL (C2-X-033, C2-X-052, C2-X-053): registers an extension. Its
    /// renderers and transform take part in the render calls of this host.
    ///
    /// # Errors
    ///
    /// [`Error::Option`] for an unqualified name, an empty version, a name and
    /// version already registered, or two renderers for one channel.
    pub fn register_extension(&mut self, extension: Extension) -> Result<(), Error> {
        self.extensions.register(extension)
    }

    /// PROVISIONAL: enables a standard extension of `data/extensions.json`.
    /// This engine has `carve.tabs` (C2-X-039): its matcher claims `tabs`
    /// divs in [`Carve::parse`] and the render calls, and with `renderer` its
    /// standard renderers render it in both channels (C2-X-043, C2-X-052).
    ///
    /// # Errors
    ///
    /// [`Error::Option`] for a name this engine has no standard extension for.
    pub fn enable_standard(&mut self, name: &str, renderer: bool) -> Result<(), Error> {
        // C2-X-057: with its renderer, `carve.wiki` is the wikilinks bundle.
        if name == "carve.wiki" && renderer {
            return self.register(extensions::wikilinks(
                extensions::WikilinksOptions::default(),
            ));
        }
        // C2-X-058: with its renderer, `carve.cite` is the citations bundle.
        if name == "carve.cite" && renderer {
            return self.register(extensions::citations(
                extensions::CitationsOptions::default(),
            ));
        }
        if let Some(mut bundle) = extensions::standard(name) {
            if !renderer {
                bundle = bundle.without_renderers();
            }
            // C2-X-072: `carve.glossary` brings `carve.term` and `carve.index`
            // brings `carve.indexTerm`; a member that another standard name
            // already brought registers once, keeping a renderer either asked for.
            let mut upgrade = Vec::new();
            let mut taken = Vec::new();
            for e in std::mem::take(&mut bundle.extensions) {
                let by = |own: bool| {
                    self.brought
                        .iter()
                        .any(|(member, via)| *member == e.declaration.name && (via == name) == own)
                };
                let shared = by(false) && !by(true);
                if !shared {
                    bundle.extensions.push(e);
                    continue;
                }
                taken.push(e.declaration.name.clone());
                if !e.renderers.is_empty() && !self.extensions.renders(&e.declaration) {
                    upgrade.push(e);
                }
            }
            bundle.matchers.retain(|m| !taken.contains(&m.extension));
            let members: Vec<String> = bundle
                .extensions
                .iter()
                .map(|e| e.declaration.name.clone())
                .chain(taken)
                .collect();
            self.register(bundle)?;
            for e in upgrade {
                self.extensions.replace(e);
            }
            self.brought
                .extend(members.into_iter().map(|m| (m, name.to_string())));
            return Ok(());
        }
        self.standard.enable(name, renderer)
    }

    /// Registers the standard tabs renderer with its host mode, `css` or `aria`
    /// (C2-X-043, C2-X-048, C2-X-056).
    ///
    /// # Errors
    ///
    /// [`Error::Option`] for a mode other than `css` or `aria`.
    pub fn enable_standard_tabs_renderer(&mut self, mode: &str) -> Result<(), Error> {
        let aria = match mode {
            "css" => false,
            "aria" => true,
            _ => {
                return Err(Error::option(
                    "mode",
                    "tabs renderer mode must be css or aria",
                ));
            }
        };
        self.enable_standard("carve.tabs", true)?;
        self.standard.tabs_aria = aria;
        Ok(())
    }

    /// Registers the standard `carve.cite` renderer, the citations bundle, with
    /// its host mode, `numbered` or `author-date` (C2-X-058, C2-X-068).
    ///
    /// # Errors
    ///
    /// [`Error::Option`] for a mode other than `numbered` or `author-date`.
    pub fn enable_standard_cite_renderer(&mut self, mode: &str) -> Result<(), Error> {
        let mode = match mode {
            "numbered" => extensions::CitationMode::Numbered,
            "author-date" => extensions::CitationMode::AuthorDate,
            _ => {
                return Err(Error::option(
                    "mode",
                    "citations mode must be numbered or author-date",
                ));
            }
        };
        self.register(extensions::citations(extensions::CitationsOptions {
            mode,
            ..extensions::CitationsOptions::default()
        }))
    }

    /// PROVISIONAL: registers a bundle of [`extensions`]: its extensions as
    /// [`Carve::register_extension`] does, and its matchers, which claim in
    /// [`Carve::parse`] and the render calls (C2-X-005).
    ///
    /// # Errors
    ///
    /// [`Error::Option`] as [`Carve::register_extension`], for a matcher of an
    /// extension the bundle does not declare, and for a second claim of one
    /// source name (C2-X-014). Nothing is registered then.
    pub fn register(&mut self, bundle: extensions::Bundle) -> Result<(), Error> {
        let mut next = self.clone();
        let mut matchers = next.matchers.clone();
        for m in &bundle.matchers {
            if !bundle
                .extensions
                .iter()
                .any(|e| e.declaration.name == m.extension)
            {
                return Err(Error::option(
                    "extensions",
                    format!(
                        "the matcher of {} names no extension of its bundle",
                        m.extension
                    ),
                ));
            }
            matchers.check(m)?;
            matchers.push(extensions::Matcher {
                extension: String::new(),
                form: m.form,
                name: m.name.clone(),
                claimer: Box::new(|_: &extensions::Claim<'_>| None),
            });
        }
        for e in bundle.extensions {
            next.extensions.register(e)?;
        }
        for m in bundle.matchers {
            next.matchers.push(m);
        }
        next.host.merge(bundle.host);
        next.quote_glyphs = next.host.quote_glyphs();
        *self = next;
        Ok(())
    }

    fn plain(&self) -> bool {
        self.extensions.is_empty()
            && self.standard.is_empty()
            && self.matchers.is_empty()
            && self.host.is_empty()
    }

    /// `parse` with the matchers of the enabled standard extensions
    /// (C2-X-005). Without them it is [`parse`].
    ///
    /// # Errors
    ///
    /// As [`parse`].
    pub fn parse<'a>(&self, input: impl Into<Input<'a>>, opts: &Options) -> Result<Tree, Error> {
        Ok(self.parse_with_diagnostics(input, opts)?.tree)
    }

    /// `parseWithDiagnostics` with the matchers of the enabled standard
    /// extensions. A claim whose source record cannot be written keeps the
    /// core node and reports `extension-transform-failed` (C2-X-051).
    ///
    /// # Errors
    ///
    /// As [`parse`].
    pub fn parse_with_diagnostics<'a>(
        &self,
        input: impl Into<Input<'a>>,
        opts: &Options,
    ) -> Result<Parsed, Error> {
        let input = input.into();
        let mut parsed = parse_with_diagnostics(input, opts)?;
        if !self.may_claim(&parsed.tree) {
            return Ok(parsed);
        }
        let opener =
            |file: Option<&str>, at: usize| claim_opener(&parsed.tree.sources, input, file, at);
        if self.standard.is_empty() && parsed.tree.sources.is_empty() {
            let claimed = parsed.tree.document.with_mut(|document| {
                self.matchers
                    .apply_owned(document, &opener, &|name| self.extensions.declaration(name))
            })?;
            re_resolve_claimed(&mut parsed.tree, opts)?;
            parsed.diagnostics.extend(claimed);
            return Ok(parsed);
        }
        let mut value = parsed.tree.value()?;
        // C2-X-005: outer nodes first, so a tabs div is claimed before its content, and one in a div that a
        // matcher names is claimed after that div.
        let left = std::cell::Cell::new(false);
        let mut failed = self.claim_standard_tabs(&mut value, &opener, &|name| {
            let mut names = self.matchers.names(extensions::Form::Div);
            let named = names.any(|n| n == name);
            left.set(left.get() || named);
            named
        });
        let claimed = if self.matchers.is_empty() {
            Vec::new()
        } else {
            self.matchers.apply(&mut value, &opener, &|name| {
                self.extensions.declaration(name)
            })
        };
        // A claimed body keeps its inline and fence candidates core in the fallback and claims them in the slots.
        if left.get() {
            failed = self.claim_standard_tabs(&mut value, &opener, &|_| false);
        }
        failed.extend(self.claim_standard(&mut value));
        let top = parsed.tree.top.take();
        // The standard claims are engine code and each host claim was read
        // back on its own (C2-X-031), so the rest of the tree needs no checks.
        parsed.tree = Tree::trusted(value, top)?;
        re_resolve_claimed(&mut parsed.tree, opts)?;
        parsed.diagnostics.extend(claimed);
        for name in failed {
            parsed.diagnostics.push(Entry {
                code: "extension-transform-failed".into(),
                severity: "warning".into(),
                channel: "render-loss".into(),
                message: format!(
                    "The extension {name} could not write its claim source; the core node was retained"
                ),
                path: None,
                range: None,
                file: None,
                foreign_type: None,
                assessment: None,
                included_by: Vec::new(),
            });
        }
        Ok(parsed)
    }

    /// Whether no matcher of the host can claim a node of any tree.
    fn claims_nothing(&self) -> bool {
        let forms = [
            extensions::Form::Div,
            extensions::Form::Inline,
            extensions::Form::Leaf,
        ];
        !(self.standard.tabs || forms.into_iter().any(|f| self.matchers.has_form(f)))
            && self.standard.inline_matchers().is_empty()
            && self.standard.fence_matchers().is_empty()
            && self
                .matchers
                .names(extensions::Form::Fence)
                .next()
                .is_none()
    }

    /// Whether the tree holds a node of a type an enabled claim reads, so the
    /// JSON pass of the claims can change it.
    fn may_claim(&self, tree: &Tree) -> bool {
        #[derive(PartialEq)]
        enum Seen {
            Nothing,
            Claimable,
            FreeJson,
        }
        fn walk(
            node: &crate::ast::owned::Node,
            hit: &dyn Fn(&crate::ast::owned::Node) -> bool,
            seen: &mut Seen,
            depth: usize,
        ) {
            if *seen != Seen::Nothing {
                return;
            }
            if depth > crate::resolve::WALK_CAP || node.has_json() {
                *seen = Seen::FreeJson;
            } else if hit(node) {
                *seen = Seen::Claimable;
            } else {
                node.for_each_child(&mut |child| walk(child, hit, seen, depth + 1));
            }
        }
        if self.claims_nothing() {
            return false;
        }
        let div = self.standard.tabs || self.matchers.has_form(extensions::Form::Div);
        let inline = !self.standard.inline_matchers().is_empty()
            || self.matchers.has_form(extensions::Form::Inline);
        let fences = self.standard.fence_matchers();
        let fence = |name: &str| {
            fences.iter().any(|(n, _)| *n == name)
                || self
                    .matchers
                    .names(extensions::Form::Fence)
                    .any(|n| n == name)
        };
        let leaf = self.matchers.has_form(extensions::Form::Leaf);
        let hit = |node: &crate::ast::owned::Node| claimable(node, [div, inline, leaf], &fence);
        // The claims also walk free JSON values, which only the wire form shows.
        let doc = tree.document();
        let mut seen = if doc.data.is_some()
            || doc.metadata.is_some()
            || doc.extensions.is_some()
            || doc.resources.is_some()
        {
            Seen::FreeJson
        } else {
            Seen::Nothing
        };
        for node in &doc.children {
            walk(node, &hit, &mut seen, 1);
        }
        match seen {
            Seen::Nothing => return false,
            Seen::Claimable => return true,
            Seen::FreeJson => {}
        }
        self.claimable_in_json(tree.json())
    }

    /// [`Self::may_claim`] read from the wire form of the tree.
    fn claimable_in_json(&self, json: &str) -> bool {
        let div = self.standard.tabs || self.matchers.has_form(extensions::Form::Div);
        let inline = !self.standard.inline_matchers().is_empty()
            || self.matchers.has_form(extensions::Form::Inline);
        // A fence is claimed by its language, the `syntax` of the code block.
        let syntax = |name: &str| json.contains(&format!(r#""syntax":{}"#, Value::from(name)));
        let fence = self
            .standard
            .fence_matchers()
            .iter()
            .any(|(name, _)| syntax(name))
            || self.matchers.names(extensions::Form::Fence).any(syntax);
        (div && json.contains(r#""type":"div""#))
            || fence
            || (inline && json.contains(r#""type":"inline_extension""#))
            || (self.matchers.has_form(extensions::Form::Leaf)
                && json.contains(r#""type":"leaf_extension""#))
    }

    /// The standard tabs claim; returns `carve.tabs` when its claim source
    /// could not be written (C2-X-051).
    fn claim_standard_tabs(
        &self,
        value: &mut Value,
        opener: &dyn Fn(Option<&str>, usize) -> Option<String>,
        outer: &dyn Fn(&str) -> bool,
    ) -> Vec<&'static str> {
        if self.standard.tabs && !standard::claim_tabs(value, opener, outer) {
            vec!["carve.tabs"]
        } else {
            Vec::new()
        }
    }

    /// The standard inline and fence claims; returns the extensions whose
    /// claim source could not be written (C2-X-051).
    fn claim_standard(&self, value: &mut Value) -> Vec<&'static str> {
        let mut failed = Vec::new();
        let matchers: Vec<_> = self
            .standard
            .inline_matchers()
            .into_iter()
            .filter(|(source, _)| {
                !self
                    .matchers
                    .names(extensions::Form::Inline)
                    .any(|name| name == *source)
            })
            .collect();
        if !matchers.is_empty() {
            failed.extend(standard::claim_inline(value, &matchers));
        }
        let fences = self.standard.fence_matchers();
        if !fences.is_empty() {
            let claimed = img_fence::claim(value, &fences);
            let declared: Vec<(&str, Value)> = claimed
                .into_iter()
                .map(|n| (n, serde_json::json!([])))
                .collect();
            if !declared.is_empty() {
                standard::declare_names(value, &declared);
            }
        }
        failed
    }

    /// `render` with the registered extensions: the source is parsed, the
    /// document transforms run on the resolved view (C2-X-053), and the view
    /// is rendered with the renderers of the channel of `opts.mode`
    /// (C2-X-052). With no extension registered it is [`render`].
    ///
    /// # Errors
    ///
    /// As [`render`].
    pub fn render<'a>(&self, input: impl Into<Input<'a>>, opts: &Options) -> Result<String, Error> {
        if self.plain() {
            return render(input, opts);
        }
        Ok(self
            .render_with_diagnostics_for(input.into(), opts, true)?
            .html)
    }

    /// `renderWithDiagnostics` with the registered extensions.
    ///
    /// # Errors
    ///
    /// As [`render_with_diagnostics`].
    pub fn render_with_diagnostics<'a>(
        &self,
        input: impl Into<Input<'a>>,
        opts: &Options,
    ) -> Result<Rendered, Error> {
        self.render_with_diagnostics_for(input.into(), opts, false)
    }

    fn render_with_diagnostics_for(
        &self,
        input: Input<'_>,
        opts: &Options,
        refuse_loss: bool,
    ) -> Result<Rendered, Error> {
        if self.plain() {
            return render_with_diagnostics(input, opts);
        }
        crate::resolve::plain::with_text_typography(
            opts.smart_typography,
            self.text_quotes(opts),
            || self.render_extended(input, opts, refuse_loss),
        )
    }

    /// C2-X-075: the quote glyphs the plain text of a render writes, only while smart typography is on.
    fn text_quotes(&self, opts: &Options) -> Option<&crate::resolve::plain::QuoteGlyphs> {
        opts.smart_typography
            .then_some(self.quote_glyphs.as_ref())
            .flatten()
    }

    fn render_extended(
        &self,
        input: Input<'_>,
        opts: &Options,
        refuse_loss: bool,
    ) -> Result<Rendered, Error> {
        options::validate_id_prefix(opts)?;
        check_length(input.len(), opts)?;
        if let Some(text) = self.arena_render_text(input, opts)
            && let Some(rendered) = self.render_text(
                text,
                opts,
                refuse_loss,
                matches!(input, Input::Text(_)) && opts.includes.is_none(),
            )
        {
            return rendered;
        }
        let parsed = self.parse_with_diagnostics(input, opts)?;
        let source = match input {
            Input::Text(text) => Some(text),
            Input::Bytes(bytes) => std::str::from_utf8(bytes).ok(),
        };
        let mut rendered = self.render_pipeline(parsed.tree, opts, refuse_loss, source)?;
        let mut diagnostics = parsed.diagnostics;
        diagnostics.append(&mut rendered.diagnostics);
        rendered.diagnostics = diagnostics;
        rendered.suppressed_diagnostics += parsed.suppressed_diagnostics;
        Ok(rendered)
    }

    /// Valid source that can render without materializing the owned tree.
    fn arena_render_text<'a>(&self, input: Input<'a>, opts: &Options) -> Option<&'a str> {
        let text = match input {
            Input::Text(text) => Some(text),
            Input::Bytes(bytes) => std::str::from_utf8(bytes).ok(),
        }?;
        (self.standard.is_empty()
            && (opts.includes.is_none() || !text.contains("{{"))
            && (!self.extensions.has_transforms() || self.extensions.owned_transforms_only())
            && (self.host.quotes.is_none()
                || !opts.smart_typography
                || !self.extensions.has_transforms()))
        .then_some(text)
    }

    /// The claims of the host's matchers on a tree of the top file in `arena`;
    /// true in the second place when a claim changed the tree.
    fn claim_arena<'a>(
        &self,
        doc: &mut crate::ast::Document<'a>,
        arena: &'a crate::Arena,
        text: &str,
    ) -> Result<(Vec<Entry>, bool), Error> {
        if self.claims_nothing() {
            return Ok((Vec::new(), false));
        }
        // Without includes every node is of the top file.
        let opener = |file: Option<&str>, at: usize| {
            file.is_none()
                .then(|| standard::opener_name(text, at))
                .flatten()
        };
        self.matchers.apply_arena(doc, arena, &opener, &|name| {
            self.extensions.declaration(name)
        })
    }

    /// The render of a source in one arena: parse, claims, transforms and
    /// render, with no owned or JSON copy of the whole tree (carve-rs#4366).
    /// `None` when the parse refuses the source, which the general path reports,
    /// and for snippet uses beside document transforms, which it renders.
    fn render_text(
        &self,
        text: &str,
        opts: &Options,
        refuse_loss: bool,
        claim_before_resolve: bool,
    ) -> Option<Result<Rendered, Error>> {
        // C2-N-091: snippet uses meet document transforms on the general path, which keeps their carriers.
        if self.extensions.has_transforms() && text.contains("{{") {
            return None;
        }
        let arena = crate::Arena::for_input(text);
        let mut found = Vec::new();
        let mut expanded = Vec::new();
        let mut snippets = None;
        let mut claimed: Result<(Vec<Entry>, bool), Error> = Ok((Vec::new(), false));
        // C2-X-005: engine claimers read no resolution result, so they run on
        // the core parse and one resolve of the claimed tree gives what
        // resolving it again after the claims gave; so does a transform that
        // reads none. A host claimer sees the resolved tree, as in `parse`.
        let early_claims = self.matchers.engine_only() && claim_before_resolve;
        let early = early_claims && self.extensions.parsed_arena_transforms_only();
        let mut early_shift_override = None;
        let prepared = crate::prepare_expanding(
            text,
            opts,
            &arena,
            &mut found,
            &mut |doc| {
                if early_claims {
                    claimed = self.claim_arena(doc, &arena, text);
                    let shifted = crate::heading_shift::apply(doc.children, opts.heading_shift);
                    early_shift_override = crate::heading_shift::shifted_fact(
                        shifted,
                        opts.heading_shift,
                        self.extensions.has_transforms(),
                    );
                }
                if early && claimed.is_ok() {
                    self.extensions.transform_parsed_arena(doc, &arena);
                }
            },
            Some((&mut expanded, &mut snippets)),
        );
        found.extend(
            expanded
                .iter()
                .map(crate::snippet::expand::Finding::diagnostic),
        );
        let (mut doc, _, _) = prepared.ok()?;
        let mut late_shift_override = None;
        if !early_claims {
            claimed = self.claim_arena(&mut doc, &arena, text);
            let shifted = crate::heading_shift::apply(doc.children, opts.heading_shift);
            late_shift_override = crate::heading_shift::shifted_fact(
                shifted,
                opts.heading_shift,
                self.extensions.has_transforms(),
            );
        }
        early_slots_resolved(early_claims, claimed.as_ref(), &doc)?;
        let shift_override = early_shift_override.or(late_shift_override);
        let (mut diagnostics, suppressed) = record::cap_includes(&found);
        let changed = match claimed {
            Ok((entries, changed)) => {
                diagnostics.extend(entries);
                changed && !early_claims
            }
            Err(e) => return Some(Err(e)),
        };
        let (doc, files) = self.resolve_claimed(doc, &arena, opts, early, changed);
        Some(
            self.render_arena(
                &doc,
                files.as_ref(),
                opts,
                Vec::new(),
                refuse_loss,
                RenderInput {
                    shift_override: shift_override.as_ref(),
                    source: Some(text),
                },
            )
            .map(|mut rendered| {
                diagnostics.append(&mut rendered.diagnostics);
                rendered.diagnostics = diagnostics;
                rendered.suppressed_diagnostics += suppressed;
                rendered
            }),
        )
    }

    /// The one-arena render's tree after its claims: transformed and resolved
    /// again where a transform or a late claim changed it.
    fn resolve_claimed<'a>(
        &self,
        mut doc: crate::ast::Document<'a>,
        arena: &'a crate::Arena,
        opts: &Options,
        early: bool,
        changed: bool,
    ) -> (
        crate::ast::Document<'a>,
        Option<crate::resolve::files::Files<'a>>,
    ) {
        if early {
            (doc, None)
        } else if self.extensions.has_transforms() {
            // C2-X-053: a transform sees the resolved view, which is resolved again after it.
            if changed {
                let _ = crate::resolve_tree_unflattened(&mut doc, opts, arena);
            }
            let mut owned = doc.owned();
            self.extensions.transform_owned(&mut owned);
            let mut doc = owned.in_arena(arena);
            let files = crate::resolve_tree(&mut doc, opts, arena);
            (doc, files)
        } else if changed {
            let files = crate::resolve_tree(&mut doc, opts, arena);
            (doc, files)
        } else {
            (doc, None)
        }
    }

    /// `render` of a supplied tree with the registered extensions.
    ///
    /// # Errors
    ///
    /// As [`render_tree`].
    pub fn render_tree(&self, tree: &Tree, opts: &Options) -> Result<String, Error> {
        options::validate_id_prefix(opts)?;
        if self.plain() {
            let rendered = crate::render_tree_with_diagnostics(tree.document(), opts)?;
            return Ok(finish_render(rendered, opts, true)?.html);
        }
        Ok(self.render_pipeline(tree.clone(), opts, true, None)?.html)
    }

    /// `renderWithDiagnostics` of a supplied tree with the registered extensions.
    ///
    /// # Errors
    ///
    /// As [`render_tree`].
    pub fn render_tree_with_diagnostics(
        &self,
        tree: &Tree,
        opts: &Options,
    ) -> Result<Rendered, Error> {
        if self.plain() {
            return render_tree_with_diagnostics(tree, opts);
        }
        self.render_pipeline(tree.clone(), opts, false, None)
    }

    fn render_pipeline(
        &self,
        tree: Tree,
        opts: &Options,
        refuse_loss: bool,
        source: Option<&str>,
    ) -> Result<Rendered, Error> {
        options::validate_id_prefix(opts)?;
        crate::resolve::plain::with_text_typography(
            opts.smart_typography,
            self.text_quotes(opts),
            || self.render_view_quoted(tree, opts, refuse_loss, source),
        )
    }

    fn render_view_quoted(
        &self,
        tree: Tree,
        opts: &Options,
        refuse_loss: bool,
        source: Option<&str>,
    ) -> Result<Rendered, Error> {
        let mut tree = tree;
        let mut shifted = None;
        if opts.heading_shift != 0 {
            // C2-H-208: the shift comes before the first document transform.
            shifted = tree.document.with_mut(|d| {
                crate::heading_shift::apply_owned(&mut d.children, opts.heading_shift)
            });
            tree.json = std::sync::OnceLock::new();
            tree.canonical = true;
        }
        if opts.smart_typography
            && self.extensions.has_transforms()
            && let Some(quotes) = self.quote_glyphs.as_ref()
        {
            tree = render_quote_view(tree, quotes)?;
        }
        let shift_override = crate::heading_shift::shifted_fact(
            shifted,
            opts.heading_shift,
            self.extensions.has_transforms(),
        );
        // C2-X-053: transforms see the resolved view; without one the render resolves the tree itself.
        // C2-N-091: the view they receive is expanded; the findings of the expansion stand for it.
        let mut snippets = Vec::new();
        let mut authored = None;
        let mut kept = crate::snippet::expand::Kept::default();
        let (view, mut transform_entries) = if self.extensions.owned_transforms_only() {
            let (mut resolved, marks, carried) =
                crate::resolved_owned_expanded(tree.document(), opts, &mut snippets);
            authored = Some(marks);
            kept = carried;
            crate::snippet::expand::transforming(&mut kept, || {
                self.extensions.transform_owned(&mut resolved);
            });
            (Tree::render_view(resolved, tree.top), Vec::new())
        } else if self.extensions.has_transforms() {
            let (resolved, marks, carried) =
                crate::resolved_owned_expanded(tree.document(), opts, &mut snippets);
            authored = Some(marks);
            kept = carried;
            let view = Tree::lazy_view(resolved, tree.top);
            crate::snippet::expand::transforming(&mut kept, || self.extensions.transform(view))
        } else {
            (tree, Vec::new())
        };
        let arena = crate::Arena::new();
        let mut doc = view.document().in_arena(&arena);
        let _guard = match &authored {
            // C2-N-095: a view a transform returned is not expanded.
            Some(marks) => {
                let found = crate::snippet::expand::refuse_transformed(&mut doc, &arena, marks);
                snippets.extend(crate::snippet_diagnostics(&doc, &found));
                // C2-H-215: the nodes a transform kept still carry their snippet carriers.
                crate::snippet::expand::restore(doc.children, kept)
            }
            None => crate::expand_tree(&mut doc, opts, &arena, &mut snippets),
        };
        if !snippets.is_empty() {
            let (mut entries, _) = record::cap_includes(&snippets);
            entries.append(&mut transform_entries);
            transform_entries = entries;
        }
        let files = crate::resolve_tree(&mut doc, opts, &arena);
        self.render_arena(
            &doc,
            files.as_ref(),
            opts,
            transform_entries,
            refuse_loss,
            RenderInput {
                shift_override: shift_override.as_ref(),
                source,
            },
        )
    }

    /// Renders a tree in an arena that [`crate::resolve_tree`] resolved with
    /// the registered renderers, and finishes the record.
    fn render_arena<'a>(
        &self,
        doc: &crate::ast::Document<'a>,
        files: Option<&crate::resolve::files::Files<'a>>,
        opts: &Options,
        transform_entries: Vec<Entry>,
        refuse_loss: bool,
        input: RenderInput<'_>,
    ) -> Result<Rendered, Error> {
        let used_ids = || standard::UsedIds::of_arena(doc);
        let host = extension::Host::new(
            &self.extensions,
            self.standard,
            &self.host,
            opts,
            &used_ids,
            doc.extensions,
            self.diff_inert_renderer,
        );
        let rendered =
            crate::render_arena_hooked(doc, opts, files, &host, input.shift_override, input.source);
        let (entries, suppressed) = record::cap_includes(&rendered.diagnostics);
        let mut diagnostics = transform_entries;
        diagnostics.extend(entries);
        diagnostics.extend(host.failures());
        let (dropped, lost) = limit(
            opts,
            &mut diagnostics,
            &rendered.dropped_losses,
            refuse_loss,
        )?;
        Ok(Rendered {
            html: if opts.strict_losses && lost {
                String::new()
            } else {
                rendered.html
            },
            diagnostics,
            suppressed_diagnostics: suppressed + dropped,
        })
    }

    /// `write`: the Carve source of a tree.
    ///
    /// # Errors
    ///
    /// [`Error::Write`] for a writer loss (C2-W-134).
    pub fn write(&self, tree: &Tree, opts: &WriteOptions) -> Result<String, Error> {
        refuse_losses(self.write_with_diagnostics(tree, opts)?)
    }

    /// `writeWithDiagnostics`: the Carve source of a tree and the record.
    ///
    /// # Errors
    ///
    /// As [`Carve::write`].
    pub fn write_with_diagnostics(
        &self,
        tree: &Tree,
        opts: &WriteOptions,
    ) -> Result<Written, Error> {
        self.write_to("carve", tree, opts)
            .map_err(|e| unsupported_as(e, "write"))
    }

    /// Writes a tree with the writer of `target`: `html`, `carve`, the
    /// exports `markdown`, `plain` and `ansi`, and the targets registered on
    /// this host.
    ///
    /// # Errors
    ///
    /// [`Error::Option`] for a target with no writer, naming the known
    /// targets; the writer's error.
    pub fn write_to(
        &self,
        target: &str,
        tree: &Tree,
        opts: &WriteOptions,
    ) -> Result<Written, Error> {
        let Some(writer) = self.writers.get(target) else {
            return Err(Error::option(
                "target",
                format!(
                    "unknown writer target \"{target}\"; known targets: {}",
                    self.writers.targets().join(", ")
                ),
            ));
        };
        let export_target = crate::export::Target::from_name(target);
        if !opts.render.id_prefix.is_empty() && (target == "carve" || export_target.is_some()) {
            return Err(Error::option(
                "idPrefix",
                format!("the {target} writer does not read it"),
            ));
        }
        if let Some(export_target) = export_target {
            let mut export_options = crate::export::ExportOptions::from_render(&opts.render);
            export_options.quote_glyphs.clone_from(&self.host.quotes);
            export_options.apostrophe.clone_from(&self.host.apostrophe);
            export_options.use_colors = opts.ansi_colors.unwrap_or(true);
            // The opt-in 0.1 Markdown carriers; the text targets ignore `roundtrip`.
            export_options.roundtrip =
                export_target == crate::export::Target::Markdown && opts.render.roundtrip;
            return crate::export::export_to(export_target, tree, &export_options);
        }
        writer.write(tree, &self.with_standard(opts))
    }

    /// `opts` with the standard extensions this host enables, so the writer's
    /// readback claims what this host's parse claims (C2-X-005).
    fn with_standard<'o>(&self, opts: &'o WriteOptions) -> std::borrow::Cow<'o, WriteOptions> {
        let tabs = "carve.tabs";
        if !self.standard.tabs || opts.extensions.iter().any(|e| e == tabs) {
            return std::borrow::Cow::Borrowed(opts);
        }
        let mut owned = opts.clone();
        owned.extensions.push(tabs.into());
        std::borrow::Cow::Owned(owned)
    }

    /// `format`: the canonical Carve source of a source (C2-W-001).
    ///
    /// # Errors
    ///
    /// As [`Carve::write`], and [`Error::Input`] for an input too long.
    pub fn format<'a>(
        &self,
        input: impl Into<Input<'a>>,
        opts: &WriteOptions,
    ) -> Result<String, Error> {
        refuse_losses(self.format_with_diagnostics(input, opts)?)
    }

    /// `formatWithDiagnostics`.
    ///
    /// # Errors
    ///
    /// As [`Carve::format`].
    pub fn format_with_diagnostics<'a>(
        &self,
        input: impl Into<Input<'a>>,
        opts: &WriteOptions,
    ) -> Result<Written, Error> {
        if self.writers.get("carve").is_none() {
            return Err(Error::Unsupported { call: "format" });
        }
        // C2-H-137: format reads no render option.
        if opts.render.profile != Profile::default() {
            return Err(Error::option("profile", "not an option of format"));
        }
        if !opts.render.id_prefix.is_empty() {
            return Err(Error::option("idPrefix", "not an option of format"));
        }
        writer::check_extensions(&opts.extensions)?;
        let mut host = self.clone();
        for name in &opts.extensions {
            if format_has_extension(&host, name) {
                continue;
            }
            host.enable_standard(name, false)?;
        }
        let opts = &*host.with_standard(opts);
        let input = input.into();
        let valid = match input {
            Input::Text(_) => true,
            Input::Bytes(b) => std::str::from_utf8(b).is_ok(),
        };
        let settings = crate::write::Settings {
            align_tables: opts.align_tables,
            extensions: opts.extensions.clone(),
            layout: None,
            source: valid.then(|| input.text().to_string()),
            scope: None,
            fallback_source: None,
            text_at: false,
            parsed_source: valid,
        };
        if valid && let Some(written) = format_arena(&host, input, opts, &settings)? {
            return Ok(written);
        }
        let parsed = host.parse_with_diagnostics(input, &opts.render)?;
        let doc = parsed.tree.value()?;
        // C2-W-127: `normalize` writes as if there were no sidecar. Positions of a
        // byte input with malformed UTF-8 do not index the replaced text.
        let text = input.text();
        let src = (valid && !opts.normalize).then_some(text.as_ref());
        let (output, written) = crate::write::format_tree(&doc, src, &settings);
        Ok(written_with(parsed.diagnostics, output, written))
    }
}

fn format_has_extension(host: &Carve, name: &str) -> bool {
    name == "carve.tab"
        || host.brought.iter().any(|(_, via)| via == name)
        || extensions::standard(name).is_some_and(|bundle| {
            bundle
                .extensions
                .iter()
                .all(|member| host.has_extension(&member.declaration.name))
        })
}

/// `format` of a valid text input on the arena parse, where the owned tree would be the
/// same: no include and no matcher of `host` that could claim a node. `None` otherwise.
fn format_arena(
    host: &Carve,
    input: Input<'_>,
    opts: &WriteOptions,
    settings: &crate::write::Settings,
) -> Result<Option<Written>, Error> {
    if opts.render.includes.is_some()
        || !host.standard.is_empty()
        || !host.matchers.engine_only()
        || host.extensions.has_transforms()
    {
        return Ok(None);
    }
    check_length(input.len(), &opts.render)?;
    let pool = crate::write::Pool::new();
    let text = input.text();
    let arena = Arena::for_input(&text);
    let mut found = Vec::new();
    let Ok((mut doc, _, None)) = crate::prepare(&text, &opts.render, &arena, &mut found) else {
        return Ok(None);
    };
    let (claims, changed) = host.claim_arena(&mut doc, &arena, &text)?;
    if changed {
        let _ = crate::resolve_tree_unflattened(&mut doc, &opts.render, &arena);
    }
    let doc = crate::view::V::Doc(arena.alloc(doc));
    let src = (!opts.normalize).then_some(text.as_ref());
    let (output, written) = crate::write::format_view(doc, &pool, src, settings);
    let (mut diagnostics, _) = record::cap_includes(&found);
    diagnostics.extend(claims);
    input.remap(&mut diagnostics);
    Ok(Some(written_with(diagnostics, output, written)))
}

/// The result of `format`: the parse record, then the writer's.
fn written_with(parsed: Vec<Entry>, output: String, written: Vec<Entry>) -> Written {
    // C2-N-005: a processor whose output is Carve source expands nothing.
    let mut diagnostics: Vec<Entry> = parsed
        .into_iter()
        .filter(|e| e.code != "include-no-resolver")
        .collect();
    diagnostics.extend(written);
    Written {
        output,
        diagnostics,
    }
}

/// C2-W-134: a call that returns only source refuses a result with a writer loss.
fn refuse_losses(written: Written) -> Result<String, Error> {
    if !crate::write::has_loss(&written.diagnostics) {
        return Ok(written.output);
    }
    let found: Vec<String> = written
        .diagnostics
        .iter()
        .filter(|e| crate::write::has_loss(std::slice::from_ref(e)))
        .map(|e| format!("{} at {}", e.code, e.path.as_deref().unwrap_or("")))
        .collect();
    Err(Error::Write {
        target: "carve".into(),
        message: format!(
            "the source cannot be returned without its loss report: {}",
            found.join(", ")
        ),
        diagnostics: written.diagnostics,
    })
}

fn unsupported_as(e: Error, call: &'static str) -> Error {
    match e {
        Error::Unsupported { .. } => Error::Unsupported { call },
        other => other,
    }
}

/// C2-H-163: a source longer than the `max_length` of its profile is
/// refused before it is parsed; any source past `u32::MAX` bytes too.
fn check_length(len: usize, opts: &Options) -> Result<(), Error> {
    let profile = opts.profile.name();
    let limit = crate::tables::PROFILES
        .iter()
        .find(|p| p.name == profile)
        .and_then(|p| p.max_length)
        .unwrap_or(u32::MAX as usize)
        .min(u32::MAX as usize);
    if len > limit {
        return Err(Error::Input {
            profile: profile.to_string(),
            limit,
        });
    }
    Ok(())
}

/// A tree's JSON text as a value; trees nest past `serde_json`'s default
/// recursion limit of 128.
pub(crate) fn deep_json(text: &str) -> serde_json::Result<Value> {
    let mut de = serde_json::Deserializer::from_str(text);
    de.disable_recursion_limit();
    let value = <Value as serde::Deserialize>::deserialize(&mut de)?;
    de.end()?;
    Ok(value)
}

/// `parse`: the resolved tree of a source, includes expanded when
/// `opts.includes` is set (C2-A-106, C2-B-218).
///
/// # Errors
///
/// [`Error::Input`] for a source longer than its profile accepts.
pub fn parse<'a>(input: impl Into<Input<'a>>, opts: &Options) -> Result<Tree, Error> {
    Ok(parse_collecting(input.into(), opts, &mut Vec::new())?.0)
}

/// [`parse`], adding the parse diagnostics to `diags` where the tree came
/// from the same pass; the flag says whether it did.
fn parse_collecting(
    input: Input<'_>,
    opts: &Options,
    diags: &mut Vec<crate::diagnostic::Diagnostic>,
) -> Result<(Tree, bool), Error> {
    check_length(input.len(), opts)?;
    let top = opts.includes.as_ref().and_then(|i| i.file.clone());
    // The engine's own tree skips the reader checks, which cost about 70
    // times the parse (carve-rs#4336); a decoded tree still runs them.
    match input {
        Input::Bytes(bytes) if std::str::from_utf8(bytes).is_err() && opts.includes.is_some() => {
            let (json, document, sources) =
                crate::tree_parts_with_sources_bytes(bytes, opts, diags).ok_or_else(|| {
                    Error::Input {
                        profile: "source".into(),
                        limit: u32::MAX as usize,
                    }
                })?;
            Ok((
                Tree::parsed(document, json, top, sources, opts.heading_ids),
                true,
            ))
        }
        Input::Bytes(bytes) if std::str::from_utf8(bytes).is_err() => {
            let arena = Arena::new();
            let doc = crate::try_parse_resolved_bytes_in(bytes, opts, &arena)?;
            let tree = Tree::parsed(
                doc.owned(),
                None,
                top,
                std::collections::HashMap::new(),
                opts.heading_ids,
            );
            Ok((tree, false))
        }
        _ => match crate::tree_parts_with_sources(&input.text(), opts, diags) {
            Some((json, document, sources)) => Ok((
                Tree::parsed(document, json, top, sources, opts.heading_ids),
                true,
            )),
            None => Ok((Tree::read("", top)?, true)),
        },
    }
}

/// `parseWithDiagnostics`: the tree, the parse record and the count of
/// include entries held back past `include_diagnostics` (C2-T-024).
///
/// # Errors
///
/// As [`parse`].
pub fn parse_with_diagnostics<'a>(
    input: impl Into<Input<'a>>,
    opts: &Options,
) -> Result<Parsed, Error> {
    let input = input.into();
    let mut found = Vec::new();
    let (tree, collected) = parse_collecting(input, opts, &mut found)?;
    if !collected {
        found = crate::parse_diagnostics(&input.text(), opts);
    }
    let (mut diagnostics, suppressed_diagnostics) = record::cap_includes(&found);
    // The resolver's byte-source path already reports original byte offsets.
    if !matches!(input, Input::Bytes(bytes) if opts.includes.is_some() && std::str::from_utf8(bytes).is_err())
    {
        input.remap(&mut diagnostics);
    }
    Ok(Parsed {
        tree,
        diagnostics,
        suppressed_diagnostics,
    })
}

/// `parseWithLayout` (C2-A-003): the tree, diagnostics and source layout.
///
/// # Errors
///
/// As [`parse_with_diagnostics`].
pub fn parse_with_layout<'a>(
    input: impl Into<Input<'a>>,
    opts: &Options,
) -> Result<ParsedLayout, Error> {
    parse_with_layout_for(&Carve::default(), input, opts)
}

fn parse_with_layout_for<'a>(
    host: &Carve,
    input: impl Into<Input<'a>>,
    opts: &Options,
) -> Result<ParsedLayout, Error> {
    let input = input.into();
    let text = input.text();
    let source = text.as_ref();
    let parsed = host.parse_with_diagnostics(input, opts)?;
    let layout = layout::build(source, &parsed.tree, input)?;
    Ok(ParsedLayout {
        tree: parsed.tree,
        diagnostics: parsed.diagnostics,
        suppressed_diagnostics: parsed.suppressed_diagnostics,
        layout,
    })
}

/// `render`: the HTML of a source (C2-H-137).
///
/// # Errors
///
/// [`Error::Input`] for a source longer than its profile accepts;
/// [`Error::Render`] for a loss under `strictLosses`.
pub fn render<'a>(input: impl Into<Input<'a>>, opts: &Options) -> Result<String, Error> {
    let input = input.into();
    options::validate_id_prefix(opts)?;
    check_length(input.len(), opts)?;
    Ok(match input {
        Input::Text(s) => crate::try_render(s, opts)?,
        Input::Bytes(b) => crate::try_render_bytes(b, opts)?,
    })
}

/// `render` of a supplied tree, which is resolved anew (C2-A-135).
///
/// # Errors
///
/// [`Error::Render`] for a loss under `strictLosses`.
pub fn render_tree(tree: &Tree, opts: &Options) -> Result<String, Error> {
    options::validate_id_prefix(opts)?;
    Ok(crate::render_tree(tree.document(), opts)?)
}

/// `renderWithDiagnostics`: the HTML and the record of the parse and the
/// render.
///
/// # Errors
///
/// Input and option errors can refuse; a strict render loss returns an empty
/// HTML string and the error entries of the record.
pub fn render_with_diagnostics<'a>(
    input: impl Into<Input<'a>>,
    opts: &Options,
) -> Result<Rendered, Error> {
    let input = input.into();
    options::validate_id_prefix(opts)?;
    check_length(input.len(), opts)?;
    let rendered = crate::render_with_diagnostics(&input.text(), opts);
    let mut rendered = finish_render(rendered, opts, false)?;
    input.remap(&mut rendered.diagnostics);
    Ok(rendered)
}

/// `renderWithDiagnostics` of a supplied tree.
///
/// # Errors
///
/// As [`render_tree`].
pub fn render_tree_with_diagnostics(tree: &Tree, opts: &Options) -> Result<Rendered, Error> {
    options::validate_id_prefix(opts)?;
    let rendered = crate::render_tree_with_diagnostics(tree.document(), opts)?;
    finish_render(rendered, opts, false)
}

fn finish_render(
    rendered: crate::Rendered,
    opts: &Options,
    refuse_loss: bool,
) -> Result<Rendered, Error> {
    let (mut diagnostics, suppressed) = record::cap_includes(&rendered.diagnostics);
    let (dropped, lost) = limit(
        opts,
        &mut diagnostics,
        &rendered.dropped_losses,
        refuse_loss,
    )?;
    Ok(Rendered {
        html: if opts.strict_losses && lost {
            String::new()
        } else {
            rendered.html
        },
        diagnostics,
        suppressed_diagnostics: suppressed + dropped,
    })
}

/// C2-H-204, C2-H-205, C2-H-130: leaves allowed losses out, keeps the first
/// `max_losses` of the others. Returns the number not kept and whether any
/// unallowed loss occurred. A source-only render may request the typed refusal.
fn limit(
    opts: &Options,
    diagnostics: &mut Vec<Entry>,
    dropped: &[&str],
    refuse_loss: bool,
) -> Result<(usize, bool), Error> {
    let loss = |e: &Entry| e.channel == "render-loss";
    diagnostics.retain(|e| !(loss(e) && opts.allows(e.code.as_str())));
    let mut codes: Vec<String> = Vec::new();
    let mut kept = 0usize;
    let mut cut = dropped.len();
    diagnostics.retain_mut(|e| {
        if !loss(e) {
            return true;
        }
        codes.push(e.code.to_string());
        kept += 1;
        cut += usize::from(kept > opts.max_losses);
        if opts.strict_losses {
            e.severity = "error".into();
        }
        kept <= opts.max_losses
    });
    codes.extend(dropped.iter().map(|c| (*c).to_string()));
    if refuse_loss && opts.strict_losses && !codes.is_empty() {
        return Err(Error::Render { codes });
    }
    Ok((cut, !codes.is_empty()))
}

/// Source or a previously prepared lint handle.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub enum LintInput<'a> {
    /// Source text or bytes to lint now.
    Source(Input<'a>),
    /// A handle whose options and record were retained by [`prepare_lint`].
    Prepared(&'a PreparedLint),
}

impl<'a> From<Input<'a>> for LintInput<'a> {
    fn from(input: Input<'a>) -> Self {
        Self::Source(input)
    }
}

impl<'a> From<&'a str> for LintInput<'a> {
    fn from(input: &'a str) -> Self {
        Self::Source(input.into())
    }
}

impl<'a> From<&'a String> for LintInput<'a> {
    fn from(input: &'a String) -> Self {
        Self::Source(input.into())
    }
}

impl<'a> From<&'a [u8]> for LintInput<'a> {
    fn from(input: &'a [u8]) -> Self {
        Self::Source(input.into())
    }
}

impl<'a> From<&'a Vec<u8>> for LintInput<'a> {
    fn from(input: &'a Vec<u8>) -> Self {
        Self::Source(input.into())
    }
}

impl<'a> From<&'a PreparedLint> for LintInput<'a> {
    fn from(input: &'a PreparedLint) -> Self {
        Self::Prepared(input)
    }
}

/// Prepare a resolved document, parse record, and lint facts for later linting.
/// Options are captured here; the options argument to [`lint`] is ignored for
/// a prepared handle.
///
/// # Errors
///
/// As [`parse_with_diagnostics`] or [`lint`].
pub fn prepare_lint<'a>(
    input: impl Into<Input<'a>>,
    opts: &LintOptions,
) -> Result<PreparedLint, Error> {
    options::check_lint(opts)?;
    let input = input.into();
    let parse_opts = Options {
        heading_ids: opts.heading_ids,
        raw_html: opts.raw_html,
        includes: opts.includes.clone(),
        ..Options::default()
    };
    let parsed = parse_with_diagnostics(input, &parse_opts)?;
    let (lint_record, suppressed_diagnostics) = lint_source_with_suppressed(input, opts)?;
    Ok(PreparedLint {
        document: parsed.tree,
        parse_record: parsed.diagnostics,
        options: opts.clone(),
        lint_record,
        suppressed_diagnostics,
    })
}

/// `lint`: the record of a lint run, parse entries and lint findings
/// (C2-W-103, C2-T-031).
///
/// # Errors
///
/// [`Error::Option`] for an unknown rule id, a setting other than `on` or
/// `off`, or an unknown platform (C2-W-109).
pub fn lint<'a>(input: impl Into<LintInput<'a>>, opts: &LintOptions) -> Result<Vec<Entry>, Error> {
    lint_with_suppressed(input, opts).map(|(entries, _)| entries)
}

/// Lint entries with the count of include failures held back by C2-T-024.
///
/// # Errors
///
/// The same option errors as [`lint`].
pub fn lint_with_suppressed<'a>(
    input: impl Into<LintInput<'a>>,
    opts: &LintOptions,
) -> Result<(Vec<Entry>, usize), Error> {
    match input.into() {
        LintInput::Source(input) => lint_source_with_suppressed(input, opts),
        LintInput::Prepared(handle) => {
            Ok((handle.lint_record.clone(), handle.suppressed_diagnostics))
        }
    }
}

fn lint_source_with_suppressed(
    input: Input<'_>,
    opts: &LintOptions,
) -> Result<(Vec<Entry>, usize), Error> {
    options::check_lint(opts)?;
    let (mut entries, suppressed) = record::cap_includes(&crate::lint::lint(&input.text(), opts));
    input.remap(&mut entries);
    Ok((entries, suppressed))
}

/// `includeDependencies`: the include nodes of an expanded tree in tree
/// order (C2-N-083).
#[must_use]
pub fn include_dependencies(tree: &Tree) -> Vec<Dependency> {
    let arena = Arena::new();
    let doc = tree.document().in_arena(&arena);
    let mut out = Vec::new();
    crate::include::dependencies(doc.children, tree.top.as_deref(), &mut out);
    out
}

/// `encodeTree`: the JSON text of the bare tree (C2-A-012).
#[must_use]
pub fn encode_tree(tree: &Tree) -> String {
    if tree.canonical {
        return tree.json().to_string();
    }
    // serde_json's object map orders keys lexically without preserve_order.
    // Parsing the accepted tree removes input whitespace and insertion order.
    deep_json(tree.json()).map_or_else(
        |_| tree.json().to_string(),
        |value| crate::tree_number::to_string(&value),
    )
}

/// `encodeTree` with `positions` off or on.
#[must_use]
pub fn encode_tree_with(tree: &Tree, opts: EncodeOptions) -> String {
    if opts.positions {
        return encode_tree(tree);
    }
    let Ok(mut value) = crate::api::deep_json(tree.json()) else {
        return encode_tree(tree);
    };
    strip_positions(&mut value);
    crate::tree_number::to_string(&value)
}

fn strip_positions(value: &mut Value) {
    let mut pending = vec![value];
    while let Some(v) = pending.pop() {
        match v {
            Value::Object(map) => {
                if map.contains_key("type") {
                    map.remove("pos");
                }
                pending.extend(map.values_mut());
            }
            Value::Array(items) => pending.extend(items.iter_mut()),
            _ => {}
        }
    }
}

/// `encodeEnvelope`: the JSON text of the envelope of a tree (C2-A-012).
#[must_use]
pub fn encode_envelope(tree: &Tree) -> String {
    let document: Value = crate::api::deep_json(tree.json()).unwrap_or(Value::Null);
    let version = document.get("astVersion").cloned().unwrap_or(Value::Null);
    let extensions = document
        .get("extensions")
        .map(|e| format!(r#","extensions":{e}"#))
        .unwrap_or_default();
    format!(
        r#"{{"astVersion":{version}{extensions},"document":{}}}"#,
        tree.json()
    )
}

/// `decodeTree`: reads the JSON text of a 2.0 tree or envelope (C2-A-188).
///
/// # Errors
///
/// [`Error::Tree`] for a tree the schema or the reader refuses.
pub fn decode_tree(json: &str) -> Result<Tree, Error> {
    decode_tree_with(json, TreeReadOptions::default())
}

/// Optional sidecar passed to a tree reader (C2-T-005, C2-A-203).
#[derive(Debug, Clone, Copy, Default)]
#[non_exhaustive]
pub struct TreeReadOptions<'a> {
    /// Annotation ranges to check against this tree.
    pub annotations: Option<&'a Value>,
}

/// Reads a tree and optionally checks its annotation ranges.
///
/// # Errors
///
/// [`Error::Tree`] for a refused tree or sidecar.
pub fn decode_tree_with(json: &str, options: TreeReadOptions<'_>) -> Result<Tree, Error> {
    let tree = Tree::read(json, None)?;
    if let Some(annotations) = options.annotations {
        let root: Value = deep_json(tree.json())
            .map_err(|e: serde_json::Error| crate::reader::TreeError::Json(e.to_string()))?;
        crate::reader::check_annotations(&root, annotations)?;
    }
    Ok(tree)
}

/// `validateTree`: runs the reader checks on a tree (C2-A-188).
///
/// # Errors
///
/// [`Error::Tree`] for the refusal.
pub fn validate_tree(tree: &Tree) -> Result<(), Error> {
    validate_tree_with(tree, TreeReadOptions::default())
}

/// Validates a tree and optionally checks its annotation ranges.
///
/// # Errors
///
/// [`Error::Tree`] for a refused tree or sidecar.
pub fn validate_tree_with(tree: &Tree, options: TreeReadOptions<'_>) -> Result<(), Error> {
    crate::reader::read_tree_json(tree.json())?;
    if let Some(annotations) = options.annotations {
        let root: Value = deep_json(tree.json())
            .map_err(|e: serde_json::Error| crate::reader::TreeError::Json(e.to_string()))?;
        crate::reader::check_annotations(&root, annotations)?;
    }
    Ok(())
}

/// Validates a version-2 source-layout record independently of a tree (C2-L-058).
///
/// # Errors
///
/// [`Error::Layout`] with a JSON Pointer to the rejected field.
pub fn validate_layout(layout: &Value) -> Result<(), Error> {
    layout::validate(layout)
}

/// `migrateTree` (C2-A-178): a 1.x or draft tree, bare or in an envelope,
/// upgraded to contract 2.0.
///
/// # Errors
///
/// As [`migrate_tree_with`].
pub fn migrate_tree(json: &Value) -> Result<Tree, Error> {
    migrate_tree_with(json, &MigrateOptions::default()).map(|m| m.tree)
}

/// C2-H-024: a heading an early claim copied into a slot was never given its
/// document-wide id; `None` sends the render to the general path, which
/// claims the resolved tree instead.
fn early_slots_resolved(
    early_claims: bool,
    claimed: Result<&(Vec<Entry>, bool), &Error>,
    doc: &crate::ast::Document<'_>,
) -> Option<()> {
    let changed = early_claims && claimed.is_ok_and(|(_, changed)| *changed);
    (!changed || !doc.children.iter().any(slot_holds_heading)).then_some(())
}

/// Whether a block extension at or below `node` holds a heading in a slot.
fn slot_holds_heading(node: &crate::ast::Node<'_>) -> bool {
    fn json_heading(value: &Value) -> bool {
        match value {
            Value::Array(items) => items.iter().any(json_heading),
            Value::Object(map) => {
                map.get("type").and_then(Value::as_str) == Some("heading")
                    || map.values().any(json_heading)
            }
            _ => false,
        }
    }
    if let crate::ast::Node::BlockExtension(e) = node
        && e.slots.is_some_and(json_heading)
    {
        return true;
    }
    let mut found = false;
    node.for_each_child(&mut |child| found = found || slot_holds_heading(child));
    found
}

/// Whether a claim the host enables reads `node`: the div, inline and leaf
/// switches in that order, and the fence test of a code block's language.
fn claimable(
    node: &crate::ast::owned::Node,
    [div, inline, leaf]: [bool; 3],
    fence: &dyn Fn(&str) -> bool,
) -> bool {
    match node {
        crate::ast::owned::Node::Div(_) => div,
        crate::ast::owned::Node::InlineExtension(_) => inline,
        crate::ast::owned::Node::LeafExtension(_) => leaf,
        crate::ast::owned::Node::CodeBlock(c) => {
            c.syntax.as_ref().is_some_and(|s| fence(s.as_str()))
        }
        _ => false,
    }
}

#[cfg(test)]
mod may_claim_tests {
    use super::{Carve, Options, parse};
    use serde_json::Value;

    fn inputs() -> Vec<String> {
        let mut out = Vec::new();
        for (text, list) in [
            (
                include_str!("../../spec-conformance/clause-cases.json"),
                "cases",
            ),
            (
                include_str!("../../spec-conformance/examples.json"),
                "examples",
            ),
            (
                include_str!("../../spec-conformance/extensions.json"),
                "cases",
            ),
        ] {
            let mut de = serde_json::Deserializer::from_str(text);
            de.disable_recursion_limit();
            let v: Value = serde::Deserialize::deserialize(&mut de).unwrap_or_default();
            for case in v.get(list).and_then(Value::as_array).into_iter().flatten() {
                if let Some(input) = case.get("input").and_then(Value::as_str) {
                    out.push(input.to_string());
                }
            }
        }
        out
    }

    fn hosts() -> Vec<Carve> {
        let all = [
            "carve.cite",
            "carve.codeGroup",
            "carve.details",
            "carve.fencedRender.mermaid",
            "carve.imgFence.image",
            "carve.imgFence.img",
            "carve.mathBlock",
            "carve.spoiler",
            "carve.spoilerBlock",
            "carve.tabs",
            "carve.wiki",
        ];
        let mut hosts = vec![Carve::new()];
        let mut every = Carve::new();
        for name in all {
            let _ = every.enable_standard(name, name != "carve.cite");
        }
        hosts.push(every);
        for name in all {
            let mut one = Carve::new();
            if one.enable_standard(name, false).is_ok() {
                hosts.push(one);
            }
        }
        hosts
    }

    #[test]
    fn the_tree_walk_agrees_with_the_wire_form_scan() {
        let hosts = hosts();
        let mut checked = 0;
        for input in inputs() {
            let Ok(tree) = parse(input.as_str(), &Options::default()) else {
                continue;
            };
            for host in &hosts {
                let scan = !host.claims_nothing() && host.claimable_in_json(tree.json());
                assert_eq!(host.may_claim(&tree), scan, "{input:?}");
                checked += 1;
            }
        }
        assert!(checked > 1000, "{checked}");
    }
}
