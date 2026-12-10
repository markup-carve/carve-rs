//! The ProseMirror / Tiptap bridge: a 0.2 tree to a ProseMirror document and
//! back, in the schema of the carve-grammars Tiptap kit (`tiptap/tree.js`).
//! A port of the carve-php bridge, so the engines and the kit read what each
//! other saved. The README section "ProseMirror / Tiptap bridge" has the calls.
//!
//! ```
//! use carve::api::{Carve, Options, WriteOptions};
//! use carve::api::prosemirror::{from_prosemirror, to_prosemirror, ProseMirrorOptions};
//!
//! let carve = Carve::new();
//! let options = ProseMirrorOptions::default();
//! let tree = carve.parse("Some *bold* text.\n", &Options::default())?;
//! let doc = to_prosemirror(&carve, &tree, &options)?;
//! let saved = from_prosemirror(&carve, &doc.json(), &options)?;
//! let back = carve.write(&saved.tree, &WriteOptions::default())?;
//! assert_eq!(back, "Some *bold* text.\n");
//! # Ok::<(), carve::api::prosemirror::ProseMirrorError>(())
//! ```

// ProseMirror and Tiptap are product names, not code.
#![allow(clippy::doc_markdown)]

mod depth;
mod kit;
mod legacy;
mod render;
mod to_tree;

use std::collections::BTreeMap;
use std::fmt;
use std::sync::{Arc, LazyLock};

use serde_json::{Map, Value};

use super::{Carve, Error, Tree, UrlPolicy};

/// Why the bridge refused.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum ProseMirrorError {
    /// A value of the converted document the bridge cannot convert: the
    /// ProseMirror document when saving, the tree when loading. Also what a
    /// mapping callback returns to refuse its node.
    #[non_exhaustive]
    Document {
        /// The JSON pointer of the refused node or mark in the saved
        /// ProseMirror document; empty for the document itself and for a
        /// refusal while loading a tree.
        pointer: String,
        /// Why it was refused.
        reason: String,
    },
    /// A malformed `mapping` entry.
    #[non_exhaustive]
    Mapping {
        /// The JSON pointer of the entry in the mapping's JSON form, such as
        /// `/nodes/callout`; empty for the mapping itself.
        pointer: String,
        /// Why it was refused.
        reason: String,
    },
    /// An engine call refused (the tree reader, the Carve writer).
    Carve(Error),
}

impl ProseMirrorError {
    /// A [`ProseMirrorError::Document`] refusal. A mapping callback returns
    /// one with an empty pointer; saving, the bridge fills in the pointer
    /// of the node or mark the callback was given.
    #[must_use]
    pub fn document(pointer: impl Into<String>, reason: impl Into<String>) -> Self {
        Self::Document {
            pointer: pointer.into(),
            reason: reason.into(),
        }
    }

    fn mapping(kind: &str, name: &str, reason: impl Into<String>) -> Self {
        let name = name.replace('~', "~0").replace('/', "~1");
        Self::Mapping {
            pointer: format!("/{kind}/{name}"),
            reason: reason.into(),
        }
    }

    /// A callback refusal without a pointer gets the pointer of its node.
    fn at(self, at: &str) -> Self {
        match self {
            Self::Document { pointer, reason } if pointer.is_empty() => Self::document(at, reason),
            other => other,
        }
    }
}

impl fmt::Display for ProseMirrorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Document { reason, .. } | Self::Mapping { reason, .. } => f.write_str(reason),
            Self::Carve(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for ProseMirrorError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Carve(error) => Some(error),
            _ => None,
        }
    }
}

impl From<Error> for ProseMirrorError {
    fn from(error: Error) -> Self {
        Self::Carve(error)
    }
}

/// Where a mapped node stands, and so what it is saved as: a block as a
/// `div`, an inline as a `span`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Position {
    /// A block, saved as a `div`.
    Block,
    /// An inline, saved as a `span`. A mark is always inline.
    Inline,
}

impl Position {
    /// The tree type a declared entry saves to: `div` or `span`.
    #[must_use]
    pub const fn tree_type(self) -> &'static str {
        match self {
            Self::Block => "div",
            Self::Inline => "span",
        }
    }

    fn of_tree_type(name: &str) -> Option<Self> {
        match name {
            "div" => Some(Self::Block),
            "span" => Some(Self::Inline),
            _ => None,
        }
    }
}

mod sealed {
    pub trait Sealed {}
}

/// What a mapping callback can call back into: the conversion of the node's
/// content, `blocks` and `inlines`. Only the bridge implements it.
pub trait Context: sealed::Sealed {
    /// Where the node stands.
    fn position(&self) -> Position;
    /// The children converted as blocks. Saving, they are ProseMirror nodes
    /// and the result tree nodes; loading, the other way round.
    ///
    /// # Errors
    ///
    /// As the conversion.
    fn blocks(&mut self, children: &Value) -> Result<Vec<Value>, ProseMirrorError>;
    /// The children converted as inlines.
    ///
    /// # Errors
    ///
    /// As the conversion.
    fn inlines(&mut self, children: &Value) -> Result<Vec<Value>, ProseMirrorError>;
}

/// A `toTree` callback: the ProseMirror node (or mark) to a tree node. For
/// a mark it returns the inline container without `children`.
pub type ToTree =
    Arc<dyn Fn(&Value, &mut dyn Context) -> Result<Value, ProseMirrorError> + Send + Sync>;
/// A `fromTree` callback: the tree node to the ProseMirror node (or mark),
/// or `None` for a tree node that is not its own.
pub type FromTree =
    Arc<dyn Fn(&Value, &mut dyn Context) -> Result<Option<Value>, ProseMirrorError> + Send + Sync>;

/// A host node or mark saved as a `div` or `span` of one class and
/// key/value pairs.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Declared {
    /// Block (`div`) or inline (`span`). A mark is always inline.
    pub position: Position,
    /// The one class that names the type in Carve.
    pub class: String,
    /// The ProseMirror attributes to keep.
    pub attributes: Vec<String>,
    /// Whether the node has content; without it the node is an atom.
    pub content: bool,
    /// Whether the editor's node type has a `carve` attribute.
    pub carve: bool,
}

impl Declared {
    /// An atom entry with no kept attributes.
    #[must_use]
    pub fn new(position: Position, class: impl Into<String>) -> Self {
        Self {
            position,
            class: class.into(),
            attributes: Vec::new(),
            content: false,
            carve: false,
        }
    }
}

/// A host node or mark converted by a pair of callbacks; either may be
/// missing.
#[derive(Clone, Default)]
#[non_exhaustive]
pub struct Callback {
    /// Converts the ProseMirror node into a tree node.
    pub to_tree: Option<ToTree>,
    /// Converts a tree node into the ProseMirror node.
    pub from_tree: Option<FromTree>,
    /// Whether the editor's node type has a `carve` attribute.
    pub carve: bool,
}

impl Callback {
    /// An entry of both callbacks.
    #[must_use]
    pub fn new(to_tree: ToTree, from_tree: FromTree) -> Self {
        Self {
            to_tree: Some(to_tree),
            from_tree: Some(from_tree),
            carve: false,
        }
    }
}

impl fmt::Debug for Callback {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Callback")
            .field("to_tree", &self.to_tree.is_some())
            .field("from_tree", &self.from_tree.is_some())
            .field("carve", &self.carve)
            .finish()
    }
}

/// One entry of [`Mapping`].
#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum MappingEntry {
    /// See [`Declared`].
    Declared(Declared),
    /// See [`Callback`].
    Callback(Callback),
}

impl From<Declared> for MappingEntry {
    fn from(entry: Declared) -> Self {
        Self::Declared(entry)
    }
}

impl From<Callback> for MappingEntry {
    fn from(entry: Callback) -> Self {
        Self::Callback(entry)
    }
}

impl MappingEntry {
    const fn carve(&self) -> bool {
        match self {
            Self::Declared(d) => d.carve,
            Self::Callback(c) => c.carve,
        }
    }
}

/// The host's own ProseMirror nodes and marks, each name to an entry, in
/// the order they are tried.
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct Mapping {
    /// Node mappings for the adapter.
    pub nodes: Vec<(String, MappingEntry)>,
    /// Mark mappings for the adapter.
    pub marks: Vec<(String, MappingEntry)>,
}

impl Mapping {
    /// The mapping of its JSON form, `{"nodes": {...}, "marks": {...}}`,
    /// with declared entries only (`as`, `class`, `attributes`, `content`,
    /// `carve`).
    ///
    /// # Errors
    ///
    /// [`ProseMirrorError::Mapping`] for a malformed entry.
    pub fn from_json(value: &Value) -> Result<Self, ProseMirrorError> {
        let mut out = Self::default();
        if value.is_null() {
            return Ok(out);
        }
        let Value::Object(root) = value else {
            return Err(ProseMirrorError::Mapping {
                pointer: String::new(),
                reason: "mapping: expected an object with \"nodes\" and \"marks\"".into(),
            });
        };
        for kind in ["nodes", "marks"] {
            let entries = match root.get(kind) {
                None | Some(Value::Null) => continue,
                // PHP writes an empty map as `[]`.
                Some(Value::Array(a)) if a.is_empty() => continue,
                Some(Value::Object(m)) => m,
                Some(_) => {
                    return Err(ProseMirrorError::Mapping {
                        pointer: format!("/{kind}"),
                        reason: format!("mapping: \"{kind}\" must be an object"),
                    });
                }
            };
            for (name, entry) in entries {
                let entry = declared_entry(kind, name, entry)?;
                if kind == "nodes" {
                    out.nodes.push((name.clone(), entry));
                } else {
                    out.marks.push((name.clone(), entry));
                }
            }
        }
        Ok(out)
    }

    /// Checks every declared entry, as [`Mapping::from_json`] does.
    ///
    /// # Errors
    ///
    /// [`ProseMirrorError::Mapping`] for a malformed entry.
    pub fn check(&self) -> Result<(), ProseMirrorError> {
        for (kind, entries) in [("nodes", &self.nodes), ("marks", &self.marks)] {
            for (name, entry) in entries {
                if let MappingEntry::Declared(d) = entry
                    && ((kind == "marks" && d.position != Position::Inline) || d.class.is_empty())
                {
                    return Err(entry_error(kind, name));
                }
            }
        }
        Ok(())
    }

    fn node(&self, name: &str) -> Option<&MappingEntry> {
        self.nodes.iter().find(|(n, _)| n == name).map(|(_, e)| e)
    }

    fn mark(&self, name: &str) -> Option<&MappingEntry> {
        self.marks.iter().find(|(n, _)| n == name).map(|(_, e)| e)
    }
}

fn entry_error(kind: &str, name: &str) -> ProseMirrorError {
    let (what, allowed) = if kind == "marks" {
        ("mark", "span")
    } else {
        ("node", "span or div")
    };
    ProseMirrorError::mapping(
        kind,
        name,
        format!(
            "mapping: the {what} \"{name}\" needs \"as\" ({allowed}), a \"class\" and string \"attributes\", or \"toTree\" and \"fromTree\""
        ),
    )
}

fn declared_entry(kind: &str, name: &str, entry: &Value) -> Result<MappingEntry, ProseMirrorError> {
    let empty = Map::new();
    let entry = entry.as_object().unwrap_or(&empty);
    let carve = match entry.get("carve") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(_) => {
            return Err(ProseMirrorError::mapping(
                kind,
                name,
                format!("mapping: \"carve\" of \"{name}\" must be a boolean"),
            ));
        }
    };
    let position = entry
        .get("as")
        .and_then(Value::as_str)
        .and_then(Position::of_tree_type)
        .filter(|p| kind == "nodes" || *p == Position::Inline);
    let class = entry.get("class").and_then(Value::as_str);
    let attributes = match entry.get("attributes") {
        None | Some(Value::Null) => Some(Vec::new()),
        Some(Value::Array(items)) => items
            .iter()
            .map(|v| v.as_str().map(str::to_string))
            .collect::<Option<Vec<_>>>(),
        Some(_) => None,
    };
    let content = match entry.get("content") {
        None | Some(Value::Null) => Some(false),
        Some(Value::Bool(b)) => Some(*b),
        Some(_) => None,
    };
    match (position, class, attributes, content) {
        (Some(position), Some(class), Some(attributes), Some(content)) if !class.is_empty() => {
            Ok(MappingEntry::Declared(Declared {
                position,
                class: class.to_string(),
                attributes,
                content,
                carve,
            }))
        }
        _ => Err(entry_error(kind, name)),
    }
}

/// The bridge options.
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct ProseMirrorOptions {
    /// The URL policy of the editor's link and image attributes; a denied
    /// destination is null there and kept in `carve` (carve#6009).
    pub url_policy: UrlPolicy,
    /// The host's own nodes and marks.
    pub mapping: Mapping,
}

impl ProseMirrorOptions {
    /// The options of their JSON form, for bindings: `urlPolicy` as the
    /// render option spells it (`{"deny": [...]}` or `{"allow": [...]}`) and
    /// `mapping` as [`Mapping::from_json`] reads it. `null` is the default.
    ///
    /// # Errors
    ///
    /// [`ProseMirrorError::Carve`] for a refused `urlPolicy` or an unknown
    /// key; [`ProseMirrorError::Mapping`] for a malformed mapping.
    pub fn from_json(value: &Value) -> Result<Self, ProseMirrorError> {
        let mut out = Self::default();
        let fields = match value {
            Value::Null => return Ok(out),
            Value::Object(fields) => fields,
            _ => return Err(Error::option("options", "expected an object").into()),
        };
        for (key, field) in fields {
            match key.as_str() {
                "urlPolicy" if !field.is_null() => {
                    out.url_policy = super::options::url_policy(field)?;
                }
                "mapping" => out.mapping = Mapping::from_json(field)?,
                "urlPolicy" => {}
                other => {
                    return Err(Error::unknown_option(
                        other,
                        "not an option of the ProseMirror bridge",
                    )
                    .into());
                }
            }
        }
        Ok(out)
    }
}

/// A rendered ProseMirror document.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct ProseMirrorDoc {
    /// The ProseMirror `doc` node.
    pub doc: Value,
    /// The denied destinations kept out of the editor's link and image
    /// attributes.
    pub blanked: Vec<String>,
}

impl ProseMirrorDoc {
    /// The document as JSON, for the editor's `setContent()`.
    #[must_use]
    pub fn json(&self) -> String {
        self.doc.to_string()
    }
}

/// An attribute the save did not read.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct IgnoredAttribute {
    /// The JSON pointer of its node or mark in the saved document.
    pub path: String,
    /// The ProseMirror node or mark type.
    pub node_type: String,
    /// The attribute name.
    pub attribute: String,
    /// The attribute value.
    pub value: Value,
}

/// A saved ProseMirror document as a tree, with the report.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct ProseMirrorImport {
    /// The tree, read and checked.
    pub tree: Tree,
    /// For each top-level block, the index of the loaded block it came from;
    /// `None` for a block the editor added.
    pub origins: Vec<Option<usize>>,
    /// By tree path, the JSON pointer of the ProseMirror node or mark each
    /// tree node came from.
    pub pointers: BTreeMap<String, String>,
    /// The attributes the save did not read.
    pub ignored: Vec<IgnoredAttribute>,
}

impl ProseMirrorImport {
    /// The pointer of the ProseMirror node or mark the tree node at `path`
    /// came from, or of its nearest ancestor that came from one.
    #[must_use]
    pub fn pointer_for(&self, path: &str) -> Option<&str> {
        let mut at = path;
        loop {
            if let Some(p) = self.pointers.get(at) {
                return Some(p);
            }
            if at.is_empty() {
                return None;
            }
            at = at.rfind('/').map_or("", |i| at.get(..i).unwrap_or(""));
        }
    }
}

/// A ProseMirror document to save: the editor's `getJSON()` as JSON text or
/// as a decoded value.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub enum ProseMirrorInput<'a> {
    /// JSON text.
    Json(&'a str),
    /// A decoded document.
    Value(&'a Value),
}

impl<'a> From<&'a str> for ProseMirrorInput<'a> {
    fn from(json: &'a str) -> Self {
        Self::Json(json)
    }
}

impl<'a> From<&'a String> for ProseMirrorInput<'a> {
    fn from(json: &'a String) -> Self {
        Self::Json(json)
    }
}

impl<'a> From<&'a Value> for ProseMirrorInput<'a> {
    fn from(doc: &'a Value) -> Self {
        Self::Value(doc)
    }
}

/// The ProseMirror document of a tree, resolved as `render` resolves its
/// input. `carve` is the host the tree belongs to; the conversion does not
/// read it yet, so both directions of the bridge share one signature.
///
/// # Errors
///
/// [`ProseMirrorError::Mapping`] for a malformed mapping,
/// [`ProseMirrorError::Document`] for a callback that refuses, and
/// [`ProseMirrorError::Carve`] when the tree cannot be resolved.
pub fn to_prosemirror(
    carve: &Carve,
    tree: &Tree,
    options: &ProseMirrorOptions,
) -> Result<ProseMirrorDoc, ProseMirrorError> {
    let _: &Carve = carve;
    options.mapping.check()?;
    let value = render::resolved_value(tree)?;
    let (doc, blanked) = render::Renderer::new(options).render(&value)?;
    Ok(ProseMirrorDoc { doc, blanked })
}

/// The checked tree of a ProseMirror document, with the report: origins,
/// pointers and the ignored attributes. The tree is read with the
/// extension declarations of `carve`; its canonical source is
/// `carve.write(&import.tree, &write_options)`.
///
/// # Errors
///
/// [`ProseMirrorError::Document`] for JSON that is not a document of the
/// kit's schema or a node or mark with no Carve node;
/// [`ProseMirrorError::Mapping`] for a malformed mapping;
/// [`ProseMirrorError::Carve`] for a tree the reader refuses.
pub fn from_prosemirror<'a>(
    carve: &Carve,
    doc: impl Into<ProseMirrorInput<'a>>,
    options: &ProseMirrorOptions,
) -> Result<ProseMirrorImport, ProseMirrorError> {
    options.mapping.check()?;
    let mut saved = with_document(doc.into(), |doc| to_tree::Saver::new(options).save(doc))?;
    // A loaded role stays in `carve` after an edit; the content decides it.
    to_tree::with_roles(&mut saved.tree);
    let bytes = json_len(&saved.tree);
    let tree = Tree::read_value_with(saved.tree, bytes, &carve.extensions.declarations())?;
    Ok(ProseMirrorImport {
        tree,
        origins: saved.origins,
        pointers: saved.pointers,
        ignored: saved.ignored,
    })
}

/// The tree of a ProseMirror document as the kit's `toTree` builds it: a
/// JSON value, before the role pass and the tree reader of
/// [`from_prosemirror`].
///
/// # Errors
///
/// As [`from_prosemirror`], without the reader.
pub fn from_prosemirror_unchecked<'a>(
    carve: &Carve,
    doc: impl Into<ProseMirrorInput<'a>>,
    options: &ProseMirrorOptions,
) -> Result<Value, ProseMirrorError> {
    let _: &Carve = carve;
    options.mapping.check()?;
    with_document(doc.into(), |doc| {
        Ok(to_tree::Saver::new(options).save(doc)?.tree)
    })
}

fn with_document<T: Send>(
    doc: ProseMirrorInput<'_>,
    then: impl FnOnce(&Value) -> Result<T, ProseMirrorError> + Send,
) -> Result<T, ProseMirrorError> {
    if let ProseMirrorInput::Json(json) = doc {
        depth::check_text(json)?;
    }
    let convert = move || match doc {
        ProseMirrorInput::Json(json) => {
            let decoded = super::deep_json(json)
                .map_err(|e| ProseMirrorError::document("", format!("ProseMirror JSON: {e}")))?;
            depth::check_value(&ProseMirrorInput::Value(&decoded))?;
            then(&decoded)
        }
        ProseMirrorInput::Value(value) => {
            depth::check_value(&ProseMirrorInput::Value(value))?;
            then(value)
        }
    };
    if cfg!(target_family = "wasm") {
        return convert();
    }
    // Decoding and the bridge recurse once per level, as the tree reader does (C2-A-171).
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(128 * 1024 * 1024)
            .spawn_scoped(scope, convert)
            .map_err(|e| ProseMirrorError::document("", e.to_string()))?
            .join()
            .map_err(|_| ProseMirrorError::document("", "the ProseMirror conversion failed"))?
    })
}

/// The length of the JSON text of `value`, without building it.
fn json_len(value: &Value) -> usize {
    struct Count(usize);
    impl std::io::Write for Count {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0 += buf.len();
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut count = Count(0);
    serde_json::to_writer(&mut count, value).map_or(usize::MAX, |()| count.0)
}

/// A ProseMirror node or mark name of the kit and the tree type it maps to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct KitName {
    /// The ProseMirror node or mark name.
    pub prosemirror: &'static str,
    /// The tree node `type`.
    pub tree_type: &'static str,
}

/// The tree type of a ProseMirror node or mark name of the kit, or `None`
/// when the kit does not map it. `carveBlock` and `carveInline` carry a
/// whole node of any type and give `None`.
#[must_use]
pub fn carve_type_for(name: &str) -> Option<&'static str> {
    prosemirror_names()
        .iter()
        .find(|n| n.prosemirror == name)
        .map(|n| n.tree_type)
}

/// Every ProseMirror node and mark name the kit maps to one tree type.
#[must_use]
pub fn prosemirror_names() -> &'static [KitName] {
    static NAMES: LazyLock<Vec<KitName>> = LazyLock::new(kit_names);
    &NAMES
}

fn kit_names() -> Vec<KitName> {
    let name = |prosemirror, tree_type| KitName {
        prosemirror,
        tree_type,
    };
    let mut out: Vec<KitName> = Vec::new();
    for table in [kit::TEXTBLOCKS, kit::CONTAINERS, kit::MARKS] {
        for (tree, pm, _) in table {
            out.push(name(pm, tree));
        }
    }
    for (tree, pm) in kit::CODE_BLOCKS {
        out.push(name(pm, tree));
    }
    for (pm, tree) in [
        ("codeBlock", "code_block"),
        ("horizontalRule", "thematic_break"),
        ("bulletList", "list"),
        ("orderedList", "list"),
        ("taskList", "list"),
        ("listItem", "list_item"),
        ("taskItem", "list_item"),
        ("carveDefinitionList", "definition_list"),
        ("carveLineBlock", "line_block"),
        ("table", "table"),
        ("tableRow", "table_row"),
        ("tableCell", "table_cell"),
        ("tableHeader", "table_cell"),
        ("text", "text"),
        ("code", "code"),
        ("hardBreak", "hard_break"),
        ("carveSoftBreak", "soft_break"),
        ("image", "image"),
        ("carveMath", "math"),
        ("carveFootnoteRef", "footnote_ref"),
    ] {
        if !out.iter().any(|n| n.prosemirror == pm) {
            out.push(name(pm, tree));
        }
    }
    out
}
