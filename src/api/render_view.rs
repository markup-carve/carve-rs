//! C2-T-054: the transient resolved view before document transforms and HTML.

use super::{Carve, Error, Input, Options, Tree};
use crate::ast::{self, Node};
use crate::hash::AddrMap;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// A snippet-copy origin in the transient render view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct RenderOrigin {
    /// The origin kind; render views currently admit snippet copies.
    pub kind: OriginKind,
    /// The snippet name.
    pub name: String,
    /// The source position of the use, when available.
    #[serde(rename = "use")]
    pub use_position: Option<ast::Pos>,
    /// The containing snippet-copy origin, if nested.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent: Option<Box<Self>>,
}

/// A render-view origin kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum OriginKind {
    /// A snippet use admitted by resolution.
    Snippet,
}

/// A node's position in the render view's schema-declared depth-first walk.
/// The document is index zero; every node-bearing slot follows schema order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub struct RenderNodeIndex(pub usize);

/// The typed resolved tree and its transient snippet-copy origins.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct RenderView {
    /// The resolved AST document, before document transforms.
    document: ast::owned::Document,
    /// Origins keyed by the node's structural index, independent of JSON paths.
    origins: BTreeMap<RenderNodeIndex, RenderOrigin>,
}

impl RenderView {
    /// The typed resolved document.
    #[must_use]
    pub fn document(&self) -> &ast::owned::Document {
        &self.document
    }

    /// Typed snippet origins, keyed by structural node index.
    #[must_use]
    pub fn origins(&self) -> &BTreeMap<RenderNodeIndex, RenderOrigin> {
        &self.origins
    }

    /// The origin attached to a node in the schema-declared walk.
    #[must_use]
    pub fn origin(&self, node: RenderNodeIndex) -> Option<&RenderOrigin> {
        self.origins.get(&node)
    }

    /// Takes the typed document and origins out of the transient view.
    #[must_use]
    pub fn into_parts(
        self,
    ) -> (
        ast::owned::Document,
        BTreeMap<RenderNodeIndex, RenderOrigin>,
    ) {
        (self.document, self.origins)
    }
}

impl Serialize for RenderView {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::Error as _;
        let mut value = serde_json::to_value(&self.document).map_err(S::Error::custom)?;
        let fields = value
            .as_object_mut()
            .ok_or_else(|| S::Error::custom("render-view document is not an object"))?;
        fields.insert("type".into(), Value::String("document".into()));
        if !self.origins.is_empty() {
            let mut index = 0;
            walk_node_mut(&mut value, &mut index, &mut |node, index| {
                if let Some(origin) = self.origins.get(&index)
                    && let Some(fields) = node.as_object_mut()
                {
                    fields.insert(
                        "origin".into(),
                        serde_json::to_value(origin).map_err(S::Error::custom)?,
                    );
                }
                Ok::<(), S::Error>(())
            })?;
        }
        value.serialize(serializer)
    }
}

/// `renderView`: the resolved tree before document transforms and HTML (C2-T-054).
///
/// # Errors
///
/// The same input and option errors as [`super::parse`].
pub fn render_view<'a>(input: impl Into<Input<'a>>, opts: &Options) -> Result<RenderView, Error> {
    Carve::new().render_view(input, opts)
}

impl Carve {
    /// Returns the resolved render view with admitted snippet-copy origins.
    ///
    /// The returned typed tree is transient. Its `origin` fields are not fields
    /// of an interchange tree and must not be passed to a tree reader or writer.
    ///
    /// # Errors
    ///
    /// The same input and option errors as [`Self::parse`].
    pub fn render_view<'a>(
        &self,
        input: impl Into<Input<'a>>,
        opts: &Options,
    ) -> Result<RenderView, Error> {
        super::options::validate_id_prefix(opts)?;
        let input = input.into();
        super::check_length(input.len(), opts)?;
        let source_len = input.len();
        let tree = self.parse_claiming(input, opts)?.tree;
        self.render_view_tree_inner(&tree, opts, source_len)
    }

    /// Returns the render view of a validated supplied tree, without changing it.
    ///
    /// # Errors
    ///
    /// The same option errors as [`Self::render_tree`].
    pub fn render_view_tree(&self, tree: &Tree, opts: &Options) -> Result<RenderView, Error> {
        super::options::validate_id_prefix(opts)?;
        let source_len = usize::try_from(tree.document().src_byte_length.unwrap_or(0)).unwrap_or(0);
        self.render_view_tree_inner(tree, opts, source_len)
    }

    fn render_view_tree_inner(
        &self,
        tree: &Tree,
        opts: &Options,
        source_len: usize,
    ) -> Result<RenderView, Error> {
        crate::resolve::plain::with_text_typography(
            opts.smart_typography,
            self.text_quotes(opts),
            || {
                let arena = crate::Arena::new();
                let mut doc = tree.document().in_arena(&arena);
                crate::heading_shift::apply(doc.children, opts.heading_shift);
                let mut found = Vec::new();
                let settings = crate::snippet::expand::Settings {
                    roundtrip: false,
                    source_len,
                    parsed: false,
                    origins: true,
                };
                let _guard = crate::snippet::expand::expand(&mut doc, &arena, settings, &mut found);
                let _files = crate::resolve_tree_unflattened(&mut doc, opts, &arena);
                let document = doc.owned();
                let mut origins = BTreeMap::new();
                crate::snippet::expand::with_side(|side| {
                    if side.is_some_and(|side| !side.origins.is_empty()) {
                        let value = view_value(&doc)?;
                        let mut index = 0;
                        walk_node(&value, &mut index, &mut |node, index| {
                            if let Some(origin) = node.get("origin") {
                                let origin =
                                    serde_json::from_value(origin.clone()).map_err(|error| {
                                        Error::option("renderView", error.to_string())
                                    })?;
                                origins.insert(index, origin);
                            }
                            Ok::<(), Error>(())
                        })?;
                    }
                    Ok::<(), Error>(())
                })?;
                Ok(RenderView { document, origins })
            },
        )
    }
}

/// The slot order is the same order used by the generated AST child walker.
pub(crate) fn slot_rows() -> &'static Value {
    static ROWS: OnceLock<Value> = OnceLock::new();
    ROWS.get_or_init(|| {
        serde_json::from_str(include_str!("../../spec-data/node-slots.json")).unwrap_or_default()
    })
}

pub(crate) fn stamp_node(node: &Node<'_>, value: &mut Value, origins: &AddrMap<usize, Value>) {
    if let Some(origin) = origins.get(&node.payload_addr()).cloned()
        && let Some(fields) = value.as_object_mut()
    {
        fields.insert("origin".into(), origin);
    }
    let ty = value.get("type").and_then(Value::as_str).unwrap_or("");
    let slots = slot_rows().get("nodes").and_then(|nodes| nodes.get(ty));
    let mut paths = Vec::new();
    for key in slots
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        // The generated walker only visits direct AST node fields.
        if key.contains('.') || key.contains('*') {
            continue;
        }
        let Some(field) = value.get(key) else {
            continue;
        };
        if let Some(items) = field.as_array() {
            for (index, item) in items.iter().enumerate() {
                if item.get("type").is_some() {
                    paths.push(format!("/{key}/{index}"));
                }
            }
        } else if field.get("type").is_some() {
            paths.push(format!("/{key}"));
        }
    }
    let mut next = paths.into_iter();
    node.for_each_child(&mut |child| {
        if let Some(path) = next.next()
            && let Some(item) = value.pointer_mut(&path)
        {
            stamp_node(child, item, origins);
        }
    });
    debug_assert!(
        next.next().is_none(),
        "render view slot walk found extra child"
    );
}

fn view_value(doc: &ast::Document<'_>) -> Result<Value, Error> {
    let mut value = serde_json::to_value(doc)
        .map_err(|error| Error::option("renderView", format!("cannot serialize tree: {error}")))?;
    let fields = value
        .as_object_mut()
        .ok_or_else(|| Error::option("renderView", "the document is not an object"))?;
    fields.insert("type".into(), Value::String("document".into()));
    crate::snippet::expand::with_side(|side| {
        if let Some(origins) = side.map(|s| &s.origins)
            && let Some(children) = fields.get_mut("children").and_then(Value::as_array_mut)
        {
            for (node, child) in doc.children.iter().zip(children) {
                stamp_node(node, child, origins);
            }
        }
    });
    Ok(value)
}

fn walk_node<E>(
    value: &Value,
    next: &mut usize,
    visit: &mut impl FnMut(&Value, RenderNodeIndex) -> Result<(), E>,
) -> Result<(), E> {
    let index = RenderNodeIndex(*next);
    *next += 1;
    visit(value, index)?;
    let ty = value.get("type").and_then(Value::as_str).unwrap_or("");
    let slots = slot_rows().get("nodes").and_then(|nodes| nodes.get(ty));
    for row in slots
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        walk_slot(value, row, next, visit)?;
    }
    Ok(())
}

fn walk_slot<E>(
    value: &Value,
    row: &str,
    next: &mut usize,
    visit: &mut impl FnMut(&Value, RenderNodeIndex) -> Result<(), E>,
) -> Result<(), E> {
    if row.is_empty() {
        if let Some(items) = value.as_array() {
            for child in items {
                if child.get("type").is_some() {
                    walk_node(child, next, visit)?;
                }
            }
        } else if value.get("type").is_some() {
            walk_node(value, next, visit)?;
        }
    } else {
        let (head, tail) = row.split_once('.').unwrap_or((row, ""));
        if head == "*" {
            if let Some(fields) = value.as_object() {
                for child in fields.values() {
                    walk_slot(child, tail, next, visit)?;
                }
            }
        } else if let Some(child) = value.get(head) {
            walk_slot(child, tail, next, visit)?;
        }
    }
    Ok(())
}

fn walk_node_mut<E>(
    value: &mut Value,
    next: &mut usize,
    visit: &mut impl FnMut(&mut Value, RenderNodeIndex) -> Result<(), E>,
) -> Result<(), E> {
    let index = RenderNodeIndex(*next);
    *next += 1;
    visit(value, index)?;
    let ty = value.get("type").and_then(Value::as_str).unwrap_or("");
    let slots = slot_rows().get("nodes").and_then(|nodes| nodes.get(ty));
    for row in slots
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        walk_slot_mut(value, row, next, visit)?;
    }
    Ok(())
}

fn walk_slot_mut<E>(
    value: &mut Value,
    row: &str,
    next: &mut usize,
    visit: &mut impl FnMut(&mut Value, RenderNodeIndex) -> Result<(), E>,
) -> Result<(), E> {
    if row.is_empty() {
        if let Some(items) = value.as_array_mut() {
            for child in items {
                if child.get("type").is_some() {
                    walk_node_mut(child, next, visit)?;
                }
            }
        } else if value.get("type").is_some() {
            walk_node_mut(value, next, visit)?;
        }
    } else {
        let (head, tail) = row.split_once('.').unwrap_or((row, ""));
        if head == "*" {
            if let Some(fields) = value.as_object_mut() {
                for child in fields.values_mut() {
                    walk_slot_mut(child, tail, next, visit)?;
                }
            }
        } else if let Some(child) = value.get_mut(head) {
            walk_slot_mut(child, tail, next, visit)?;
        }
    }
    Ok(())
}
