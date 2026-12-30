//! The ProseMirror / Tiptap bridge: a 0.2 tree to a ProseMirror document and
//! back, in the schema of the carve-grammars Tiptap kit (`tiptap/tree.js`).
//! A port of the carve-php bridge, so the engines and the kit read what each
//! other saved. The section "ProseMirror / Tiptap bridge" of
//! `docs/rust-engine-reference.md` has the calls.
//!
//! ```
//! use carve::api::{Carve, ParseOptions, WriteOptions};
//! use carve::api::prosemirror::{from_prosemirror, to_prosemirror, ProseMirrorOptions};
//!
//! let carve = Carve::new();
//! let options = ProseMirrorOptions::default();
//! let tree = carve.parse("Some *bold* text.\n", &ParseOptions::default())?;
//! let doc = to_prosemirror(&tree, &options)?;
//! let saved = from_prosemirror(&carve, &doc.json(), &options)?;
//! let back = carve.write(&saved.tree, &WriteOptions::default())?;
//! assert_eq!(back, "Some *bold* text.\n");
//! # Ok::<(), carve::api::Error>(())
//! ```

// ProseMirror and Tiptap are product names, not code.
#![allow(clippy::doc_markdown)]

mod depth;
mod endings;
mod kit;
mod legacy;
mod marks;
mod node;
mod pointer;
mod references;
mod render;
mod render_helpers;
mod roles;
mod table_columns;
mod table_spans;
mod to_tree;
mod to_tree_helpers;

pub use node::{PmMark, PmNode};

use std::collections::BTreeMap;
use std::fmt;
use std::sync::{Arc, LazyLock};

use serde_json::{Map, Value};

use super::{Carve, Error, Tree, UrlPolicy};

/// Where a mapped node stands, and so what it is saved as: a block as a
/// `div`, an inline as a `span`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Placement {
    /// A block, saved as a `div`.
    Block,
    /// An inline, saved as a `span`. A mark is always inline.
    Inline,
}

impl Placement {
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
    /// The child type passed to this direction of conversion.
    type Input;
    /// The child type returned by this direction of conversion.
    type Output;
    /// Where the node stands.
    fn position(&self) -> Placement;
    /// The children converted as blocks. Saving, they are ProseMirror nodes
    /// and the result tree nodes; loading, the other way round.
    ///
    /// # Errors
    ///
    /// As the conversion.
    fn blocks(&mut self, children: &[Self::Input]) -> Result<Vec<Self::Output>, Error>;
    /// The children converted as inlines.
    ///
    /// # Errors
    ///
    /// As the conversion.
    fn inlines(&mut self, children: &[Self::Input]) -> Result<Vec<Self::Output>, Error>;
}

/// A `toTree` callback: the ProseMirror node (or mark) to a tree node. For
/// a mark it returns the inline container without `children`.
pub type ToTree = Arc<
    dyn Fn(
            &PmNode,
            &mut dyn Context<Input = PmNode, Output = super::ast::Node>,
        ) -> Result<super::ast::Node, Error>
        + Send
        + Sync,
>;
/// A `fromTree` callback: the tree node to the ProseMirror node (or mark),
/// or `None` for a tree node that is not its own.
pub type FromTree = Arc<
    dyn Fn(
            &super::ast::Node,
            &mut dyn Context<Input = super::ast::Node, Output = PmNode>,
        ) -> Result<Option<PmNode>, Error>
        + Send
        + Sync,
>;

/// A host node or mark saved as a `div` or `span` of one class and
/// key/value pairs.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Declared {
    /// Block (`div`) or inline (`span`). A mark is always inline.
    pub position: Placement,
    /// The one class that names the type in Carve.
    pub class: String,
    /// The ProseMirror attributes to keep.
    pub attributes: Vec<String>,
    /// Editor attributes intentionally left out of the Carve node.
    pub ignored_attributes: Vec<String>,
    /// Whether the node has content; without it the node is an atom.
    pub content: bool,
    /// Whether the editor's node type has a `carve` attribute.
    pub carve: bool,
}

impl Declared {
    /// An atom entry with no kept attributes.
    #[must_use]
    pub fn new(position: Placement, class: impl Into<String>) -> Self {
        Self {
            position,
            class: class.into(),
            attributes: Vec::new(),
            ignored_attributes: Vec::new(),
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
    /// Editor attributes intentionally left out of the Carve node.
    pub ignored_attributes: Vec<String>,
}

impl Callback {
    /// An entry of both callbacks.
    #[must_use]
    pub fn new(to_tree: ToTree, from_tree: FromTree) -> Self {
        Self {
            to_tree: Some(to_tree),
            from_tree: Some(from_tree),
            carve: false,
            ignored_attributes: Vec::new(),
        }
    }
}

impl fmt::Debug for Callback {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Callback")
            .field("to_tree", &self.to_tree.is_some())
            .field("from_tree", &self.from_tree.is_some())
            .field("carve", &self.carve)
            .field("ignored_attributes", &self.ignored_attributes)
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
    fn calls_host(&self) -> bool {
        let mut entries = self.nodes.iter().chain(&self.marks);
        entries.any(|(_, entry)| matches!(entry, MappingEntry::Callback(_)))
    }

    /// The mapping of its JSON form, `{"nodes": {...}, "marks": {...}}`,
    /// with declared entries only (`as`, `class`, `attributes`, `content`,
    /// `carve`).
    ///
    /// # Errors
    ///
    /// [`Error::ProseMirror`] for a malformed entry.
    pub fn from_json(value: &Value) -> Result<Self, Error> {
        let mut out = Self::default();
        if value.is_null() {
            return Ok(out);
        }
        let Value::Object(root) = value else {
            return Err(Error::prosemirror_mapping(
                "",
                "mapping: expected an object with \"nodes\" and \"marks\"",
            ));
        };
        for kind in ["nodes", "marks"] {
            let entries = match root.get(kind) {
                None | Some(Value::Null) => continue,
                // PHP writes an empty map as `[]`.
                Some(Value::Array(a)) if a.is_empty() => continue,
                Some(Value::Object(m)) => m,
                Some(_) => {
                    return Err(Error::prosemirror_mapping(
                        format!("/{kind}"),
                        format!("mapping: \"{kind}\" must be an object"),
                    ));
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
    /// [`Error::ProseMirror`] for a malformed entry.
    pub fn check(&self) -> Result<(), Error> {
        for (kind, entries) in [("nodes", &self.nodes), ("marks", &self.marks)] {
            for (name, entry) in entries {
                match entry {
                    MappingEntry::Declared(d) => {
                        reject_reserved_mark_attr(kind, name, &d.attributes)?;
                        if (kind == "marks" && d.position != Placement::Inline)
                            || d.class.is_empty()
                            || d.attributes
                                .iter()
                                .any(|a| d.ignored_attributes.contains(a))
                        {
                            return Err(entry_error(kind, name));
                        }
                    }
                    MappingEntry::Callback(_) => {}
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

fn entry_error(kind: &str, name: &str) -> Error {
    let (what, allowed) = if kind == "marks" {
        ("mark", "span")
    } else {
        ("node", "span or div")
    };
    mapping_error(
        kind,
        name,
        format!(
            "mapping: the {what} \"{name}\" needs \"as\" ({allowed}), a \"class\" and string \"attributes\", or \"toTree\" and \"fromTree\""
        ),
    )
}

fn mapping_error(kind: &str, name: &str, message: impl Into<String>) -> Error {
    let name = name.replace('~', "~0").replace('/', "~1");
    Error::prosemirror_mapping(format!("/{kind}/{name}"), message)
}

fn reject_reserved_mark_attr(kind: &str, name: &str, attributes: &[String]) -> Result<(), Error> {
    if kind == "marks" && attributes.iter().any(|attribute| attribute == "carve") {
        return Err(mapping_error(
            kind,
            name,
            format!(
                "mapping: the mark \"{name}\" cannot keep the attribute \"carve\": it is reserved for source metadata"
            ),
        ));
    }
    Ok(())
}

fn declared_entry(kind: &str, name: &str, entry: &Value) -> Result<MappingEntry, Error> {
    let empty = Map::new();
    let entry = entry.as_object().unwrap_or(&empty);
    let carve = match entry.get("carve") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(_) => {
            return Err(mapping_error(
                kind,
                name,
                format!("mapping: \"carve\" of \"{name}\" must be a boolean"),
            ));
        }
    };
    let position = entry
        .get("as")
        .and_then(|value| value.as_str())
        .and_then(Placement::of_tree_type)
        .filter(|p| kind == "nodes" || *p == Placement::Inline);
    let class = entry.get("class").and_then(Value::as_str);
    let attributes = match entry.get("attributes") {
        None | Some(Value::Null) => Some(Vec::new()),
        Some(Value::Array(items)) => items
            .iter()
            .map(|v| v.as_str().map(str::to_string))
            .collect::<Option<Vec<_>>>(),
        Some(_) => None,
    };
    let ignored_attributes = match entry.get("ignoredAttributes") {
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
    match (position, class, attributes, ignored_attributes, content) {
        (
            Some(position),
            Some(class),
            Some(attributes),
            Some(ignored_attributes),
            Some(content),
        ) if !class.is_empty() && !attributes.iter().any(|a| ignored_attributes.contains(a)) => {
            reject_reserved_mark_attr(kind, name, &attributes)?;
            Ok(MappingEntry::Declared(Declared {
                position,
                class: class.to_string(),
                attributes,
                ignored_attributes,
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
    /// [`Error::Option`] for a refused `urlPolicy` or an unknown
    /// key; [`Error::ProseMirror`] for a malformed mapping.
    pub fn from_json(value: &Value) -> Result<Self, Error> {
        let mut out = Self::default();
        let fields = match value {
            Value::Null => return Ok(out),
            Value::Object(fields) => fields,
            _ => return Err(Error::option("options", "expected an object")),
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
                    ));
                }
            }
        }
        Ok(out)
    }
}

/// A rendered ProseMirror document with typed editor nodes.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct ProseMirrorDoc {
    /// The ProseMirror `doc` node.
    pub doc: PmNode,
    /// The denied destinations kept out of the editor's link and image
    /// attributes.
    pub blanked: Vec<String>,
}

impl ProseMirrorDoc {
    /// The document as JSON, for the editor's `setContent()`.
    #[must_use]
    pub fn json(&self) -> String {
        serde_json::to_string(&self.doc).unwrap_or_default()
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
    /// A typed editor document.
    Node(&'a PmNode),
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

impl<'a> From<&'a PmNode> for ProseMirrorInput<'a> {
    fn from(doc: &'a PmNode) -> Self {
        Self::Node(doc)
    }
}

/// The ProseMirror document of a tree, resolved as `render` resolves its
/// input.
///
/// # Errors
///
/// [`Error::ProseMirror`] for a malformed mapping or a callback refusal,
/// or the engine error when the tree cannot be resolved.
pub fn to_prosemirror(tree: &Tree, options: &ProseMirrorOptions) -> Result<ProseMirrorDoc, Error> {
    options.mapping.check()?;
    let convert = |value: &_| {
        let (doc, blanked) = render::Renderer::new(options).render(value)?;
        let mut doc = node::pm_from_value(doc)?;
        references::mark_definitions(&mut doc, &references::fragment_definitions(tree));
        Ok(ProseMirrorDoc { doc, blanked })
    };
    // A `fromTree` callback calls back into the renderer, so its whole conversion stays on the thread of the host.
    let converted = if options.mapping.calls_host() {
        tree.on_its_stack(|| render::resolved_value(tree))
            .and_then(|value| convert(&value))
    } else {
        tree.on_its_stack(|| convert(&render::resolved_value(tree)?))
    };
    converted.map_err(Error::into_prosemirror_render)
}

/// The checked tree of a ProseMirror document, with the report: origins,
/// pointers and the ignored attributes. The tree is read with the
/// extension declarations of `carve`; its canonical source is
/// `carve.write(&import.tree, &write_options)`.
///
/// # Errors
///
/// [`Error::ProseMirror`] for an invalid editor document or mapping;
/// [`Error::Tree`] for a tree the reader refuses.
pub fn from_prosemirror<'a>(
    carve: &Carve,
    doc: impl Into<ProseMirrorInput<'a>>,
    options: &ProseMirrorOptions,
) -> Result<ProseMirrorImport, Error> {
    options.mapping.check()?;
    let declarations = carve.extensions.declarations();
    with_document(doc.into(), |doc| {
        let saved = to_tree::Saver::new(options).save(doc)?;
        let bytes = json_len(&saved.tree);
        let mut tree = Tree::read_value_with(saved.tree, bytes, &declarations)?;
        references::refresh(&mut tree, saved.defined);
        Ok(ProseMirrorImport {
            tree,
            origins: saved.origins,
            pointers: saved.pointers,
            ignored: saved.ignored,
        })
    })
}

fn with_document<T: Send>(
    doc: ProseMirrorInput<'_>,
    then: impl FnOnce(&Value) -> Result<T, Error> + Send,
) -> Result<T, Error> {
    if let ProseMirrorInput::Json(json) = doc {
        depth::check_text(json)?;
    }
    let convert = move || match doc {
        ProseMirrorInput::Json(json) => {
            let decoded = super::deep_json(json)
                .map_err(|e| Error::prosemirror_document("", format!("ProseMirror JSON: {e}")))?;
            depth::check_value(&ProseMirrorInput::Value(&decoded))?;
            then(&decoded)
        }
        ProseMirrorInput::Value(value) => {
            depth::check_value(&ProseMirrorInput::Value(value))?;
            then(value)
        }
        ProseMirrorInput::Node(node) => {
            depth::check_node(node)?;
            let value = node::pm_to_value(node)?;
            depth::check_value(&ProseMirrorInput::Value(&value))?;
            then(&value)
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
            .map_err(|e| Error::prosemirror_document("", e.to_string()))?
            .join()
            .map_err(|_| Error::prosemirror_document("", "the ProseMirror conversion failed"))?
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
        (kit::MEDIA, "paragraph"),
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
