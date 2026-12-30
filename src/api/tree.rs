//! The parsed document handle: [`Tree`], its summary and its lazily encoded
//! forms.

use super::Value;
use super::deep_view::{drop_deep, is_held_deep, on_deep_stack};
use super::error::Error;
use super::{clear_node_positions, extension, writer};
use crate::ast::owned::Document;

/// A resolved 2.0 tree that passed the reader checks (C2-A-188), with its
/// JSON wire form.
#[derive(Debug, Clone)]
pub struct Tree {
    pub(super) document: Lazy,
    /// Built on first use from `document` where the parse did not give it.
    pub(super) json: std::sync::OnceLock<String>,
    /// False only for the text of a decoded tree, whose key order and
    /// spacing are the caller's.
    pub(super) canonical: bool,
    pub(super) top: Option<String>,
    pub(super) sources: std::collections::HashMap<String, String>,
    /// The `headingIds` value this engine's parse resolved the tree with,
    /// which its generated ids carry; a decoded tree has none (carve#7175).
    pub(super) heading_ids: Option<crate::options::HeadingIds>,
    /// The UTF-8 length of the JSON text a decoded tree was read from: its
    /// claimed source length cannot scale a render budget past it (C2-H-201).
    pub(super) json_source_len: Option<usize>,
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
pub(super) struct Lazy {
    pub(super) document: std::sync::OnceLock<Document>,
    /// Validated during import; moved to `document` on first access.
    pending: std::sync::Mutex<Document>,
    /// A view with snippet copies that a host callback holds, on a stack too small to copy or drop it.
    deep: bool,
}

impl Clone for Lazy {
    fn clone(&self) -> Self {
        let copy = || Self {
            document: self.document.clone(),
            pending: std::sync::Mutex::new(
                self.pending
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .clone(),
            ),
            deep: self.deep,
        };
        if self.deep {
            on_deep_stack(|| Ok(copy())).unwrap_or_else(|_| copy())
        } else {
            copy()
        }
    }
}

impl Drop for Lazy {
    fn drop(&mut self) {
        if self.deep {
            let document = self.take();
            if !document.children.is_empty() {
                drop_deep(document);
            }
        }
    }
}

impl From<Document> for Lazy {
    fn from(document: Document) -> Self {
        Self {
            deep: is_held_deep(&document.children),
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
            deep: false,
        }
    }

    pub(super) const fn mark_deep(&mut self) {
        self.deep = true;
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

    pub(super) fn take(&mut self) -> Document {
        self.document.take().unwrap_or_else(|| {
            std::mem::take(
                self.pending
                    .get_mut()
                    .unwrap_or_else(std::sync::PoisonError::into_inner),
            )
        })
    }

    pub(super) fn with_mut<R>(&mut self, f: impl FnOnce(&mut Document) -> R) -> R {
        let mut document = self.take();
        let out = f(&mut document);
        let deep = self.deep;
        *self = document.into();
        self.deep |= deep;
        out
    }
}

impl Tree {
    /// A mutable writer candidate needs the document, but not the cached JSON wire form.
    pub(super) fn clone_for_write_repair(&self) -> Self {
        Self {
            document: self.document().to_owned().into(),
            json: std::sync::OnceLock::new(),
            canonical: self.canonical,
            top: self.top.clone(),
            sources: self.sources.clone(),
            heading_ids: self.heading_ids,
            json_source_len: self.json_source_len,
        }
    }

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
        self.json.get_or_init(|| {
            let encode = || crate::owned_json(self.document());
            self.on_its_stack(|| Ok(encode()))
                .unwrap_or_else(|_| encode())
        })
    }

    pub(super) const fn is_deep(&self) -> bool {
        self.document.deep
    }

    /// Runs engine code that recurses over the tree, on a deep stack for a view a host callback holds.
    pub(crate) fn on_its_stack<T: Send>(
        &self,
        run: impl FnOnce() -> Result<T, Error> + Send,
    ) -> Result<T, Error> {
        if self.document.deep {
            on_deep_stack(run)
        } else {
            run()
        }
    }

    /// [`Tree::on_its_stack`] for engine code over two trees.
    pub(super) fn on_the_stack_of_both<T: Send>(
        &self,
        other: &Self,
        run: impl FnOnce() -> Result<T, Error> + Send,
    ) -> Result<T, Error> {
        if self.is_deep() { self } else { other }.on_its_stack(run)
    }

    /// The wire form as a JSON value, without a round trip through text
    /// where the wire form was not built yet.
    pub(crate) fn value(&self) -> Result<Value, Error> {
        if let Some(json) = self.json.get() {
            return writer::tree_value(json);
        }
        let mut value =
            crate::ast::owned::owned_to_value(self.document()).map_err(|e| Error::Write {
                target: "carve".into(),
                message: e.to_string(),
                diagnostics: Vec::new(),
            })?;
        if let Some(map) = value.as_object_mut() {
            map.insert("type".into(), "document".into());
        }
        Ok(value)
    }

    pub(super) fn with_positions(mut self, positions: bool) -> Self {
        if positions {
            return self;
        }
        self.document.with_mut(|document| {
            document.pos = None;
            for node in &mut document.children {
                clear_node_positions(node);
            }
        });
        self.json = std::sync::OnceLock::new();
        self
    }

    /// A tree of the engine's own parse, whose wire form is the owned
    /// tree's encoding unless the parse gave one.
    pub(super) fn parsed(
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

    /// Whether this is the tree of the engine's own parse without a claimed extension.
    pub(crate) fn is_core_parse(&self) -> bool {
        self.heading_ids.is_some() && self.document().extensions.is_none()
    }

    pub(super) const fn resolved_with(&mut self, heading_ids: crate::options::HeadingIds) {
        self.heading_ids = Some(heading_ids);
    }

    /// The `headingIds` value the engine's own parse resolved this tree with.
    pub(crate) const fn resolved_heading_ids(&self) -> Option<crate::options::HeadingIds> {
        self.heading_ids
    }

    /// See [`Tree::json_source_len`](Tree).
    pub(crate) const fn json_source_len(&self) -> Option<usize> {
        self.json_source_len
    }

    /// The id of the top-level document, which [`include_dependencies`](super::include_dependencies)
    /// gives as `from` of a top-level include. [`parse`](super::parse) takes it from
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
    pub(super) fn read(json: &str, top: Option<String>) -> Result<Self, Error> {
        Self::read_with(json, top, &[])
    }

    pub(super) fn read_with(
        json: &str,
        top: Option<String>,
        extensions: &[extension::ExtensionDeclaration],
    ) -> Result<Self, Error> {
        let (document, wire) = crate::reader::read_tree_json_with(json, extensions)?.into_parts();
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
                        crate::api::value_json(&d)
                    }),
                true,
            ),
            Ok(value) if nul => (crate::api::value_json(&value), false),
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

    /// A tree the engine built from caller data, read with the reader checks
    /// but without a round trip through JSON text.
    pub(super) fn read_value_with(
        value: Value,
        json_bytes: usize,
        extensions: &[extension::ExtensionDeclaration],
    ) -> Result<Self, Error> {
        let (document, _) =
            crate::reader::read_tree_value_with(value, Some(json_bytes), extensions)?.into_parts();
        Ok(Self {
            document: document.into(),
            json: std::sync::OnceLock::new(),
            canonical: true,
            top: None,
            sources: std::collections::HashMap::new(),
            heading_ids: None,
            json_source_len: Some(json_bytes),
        })
    }

    pub(crate) fn from_value(value: &Value) -> Result<Self, Error> {
        Self::from_value_with(value, &[])
    }

    pub(super) fn from_value_with(
        value: &Value,
        extensions: &[extension::ExtensionDeclaration],
    ) -> Result<Self, Error> {
        Self::read_with(&value.to_string(), None, extensions)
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
            Error::Tree(crate::reader::TreeError::new(
                "",
                super::TreeErrorReason::InvalidValue,
                e.to_string(),
            ))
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
        let json = keep_wire.then(|| crate::api::value_json(&value));
        if let Some(map) = value.as_object_mut() {
            map.remove("type");
        }
        let document = crate::ast::owned::document_from_value(value).map_err(|e| {
            Error::Tree(crate::reader::TreeError::new(
                "",
                super::TreeErrorReason::InvalidValue,
                e.to_string(),
            ))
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
        let mut value = crate::ast::owned::owned_to_value(&document)
            .map_err(|e| Error::option("tree", e.to_string()))?;
        if let Some(map) = value.as_object_mut() {
            map.insert("type".into(), "document".into());
        }
        Ok(Self {
            document: document.into(),
            json: crate::api::value_json(&value).into(),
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
    pub(super) fn render_view(document: Document, top: Option<String>) -> Self {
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
