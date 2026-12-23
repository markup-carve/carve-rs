//! C2-T-054: the transient resolved view before document transforms and HTML.

use super::deep_view::{defines_snippet, on_deep_stack};
use super::{Carve, Error, Input, RenderOptions, Tree};
use crate::ast::{self, Node};
use crate::hash::AddrMap;
use crate::view::V;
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
    #[serde(rename = "use", with = "crate::ast::owned::wire")]
    pub use_position: Option<ast::owned::Pos>,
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

impl RenderNodeIndex {
    /// An index in the schema-declared depth-first render-view walk.
    #[must_use]
    pub const fn new(index: usize) -> Self {
        Self(index)
    }
}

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
        mut self,
    ) -> (
        ast::owned::Document,
        BTreeMap<RenderNodeIndex, RenderOrigin>,
    ) {
        (
            std::mem::take(&mut self.document),
            std::mem::take(&mut self.origins),
        )
    }
}

/// Nested snippet copies (C2-N-093) can be too deep for a drop that recurses once per
/// level on the stack of the caller.
impl Drop for RenderView {
    fn drop(&mut self) {
        let mut pending = vec![std::mem::take(&mut self.document.children)];
        while let Some(mut nodes) = pending.pop() {
            for node in &mut nodes {
                take_lists(node, &mut pending);
            }
        }
    }
}

/// Moves the node lists of `node` to `out`.
fn take_lists(node: &mut ast::owned::Node, out: &mut Vec<ast::owned::Children>) {
    use ast::owned::{Node, SlotMut};
    node.for_each_slot_mut(&mut |slot| match slot {
        SlotMut::List(nodes) if !nodes.is_empty() => out.push(std::mem::take(nodes)),
        SlotMut::One(node) => take_lists(node, out),
        _ => {}
    });
    let slots = match node {
        Node::BlockExtension(ext) => ext.slots.as_mut(),
        Node::InlineExtension(ext) => ext.slots.as_mut(),
        _ => None,
    };
    for slot in slots
        .into_iter()
        .flat_map(ast::owned::ExtensionSlots::iter_mut)
    {
        out.push(std::mem::take(&mut slot.nodes));
    }
}

impl Serialize for RenderView {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::Error as _;
        let mut value = crate::ast::owned::to_value(&self.document).map_err(S::Error::custom)?;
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
pub fn render_view<'a>(
    input: impl Into<Input<'a>>,
    opts: &RenderOptions,
) -> Result<RenderView, Error> {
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
        opts: &RenderOptions,
    ) -> Result<RenderView, Error> {
        super::options::validate_render_options(opts)?;
        let input = input.into();
        super::check_length(input.len(), opts)?;
        let source_len = input.len();
        let tree = self.parse_tree_claiming(input, opts)?;
        self.render_view_deep(&tree, opts, source_len)
    }

    /// Returns the render view of a validated supplied tree, without changing it.
    ///
    /// # Errors
    ///
    /// The same option errors as [`Self::render_tree`].
    pub fn render_view_tree(&self, tree: &Tree, opts: &RenderOptions) -> Result<RenderView, Error> {
        super::options::validate_render_options(opts)?;
        let source_len = usize::try_from(tree.document().src_byte_length.unwrap_or(0)).unwrap_or(0);
        self.render_view_deep(tree, opts, source_len)
    }

    fn render_view_deep(
        &self,
        tree: &Tree,
        opts: &RenderOptions,
        source_len: usize,
    ) -> Result<RenderView, Error> {
        if defines_snippet(&tree.document().children) {
            on_deep_stack(|| self.render_view_tree_inner(tree, opts, source_len))
        } else {
            self.render_view_tree_inner(tree, opts, source_len)
        }
    }

    fn render_view_tree_inner(
        &self,
        tree: &Tree,
        opts: &RenderOptions,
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
                    tree: crate::snippet::expand::TreeKind::OwnedView,
                    origins: true,
                    paths: crate::snippet::expand::PathMode::Skip,
                };
                let _guard = crate::snippet::expand::expand(&mut doc, &arena, settings, &mut found);
                let _files = crate::resolve_tree_unflattened(&mut doc, opts, &arena);
                let document = doc.owned_in(&arena);
                let mut origins = BTreeMap::new();
                crate::snippet::expand::with_side(|side| {
                    if let Some(side) = side.filter(|side| !side.origins.is_empty()) {
                        let mut index = 0;
                        walk_node(V::Doc(&doc), &mut index, &mut |node, index| {
                            let origin = match node {
                                V::Node(node) => side.origins.get(&node.payload_addr()).cloned(),
                                V::Json(value) => value
                                    .get("origin")
                                    .cloned()
                                    .map(serde_json::from_value)
                                    .transpose()
                                    .map_err(|error| {
                                        Error::option("renderView", error.to_string())
                                    })?,
                                _ => None,
                            };
                            if let Some(origin) = origin {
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

pub(crate) fn stamp_node(
    node: &Node<'_>,
    value: &mut Value,
    origins: &AddrMap<usize, RenderOrigin>,
) {
    if let Some(origin) = origins.get(&node.payload_addr())
        && let Ok(origin) = serde_json::to_value(origin)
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

fn walk_node<E>(
    value: V<'_>,
    next: &mut usize,
    visit: &mut impl FnMut(V<'_>, RenderNodeIndex) -> Result<(), E>,
) -> Result<(), E> {
    let index = RenderNodeIndex(*next);
    *next += 1;
    visit(value, index)?;
    let ty = value.ty().as_str().unwrap_or("");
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
    value: V<'_>,
    row: &str,
    next: &mut usize,
    visit: &mut impl FnMut(V<'_>, RenderNodeIndex) -> Result<(), E>,
) -> Result<(), E> {
    if row.is_empty() {
        if let Some(items) = value.as_array() {
            for child in items {
                if child.ty().as_str().is_some() {
                    walk_node(child, next, visit)?;
                }
            }
        } else if value.ty().as_str().is_some() {
            walk_node(value, next, visit)?;
        }
    } else {
        let (head, tail) = row.split_once('.').unwrap_or((row, ""));
        if head == "*" {
            let mut walked = Ok(());
            value.each(&mut |_, child| {
                if walked.is_ok() {
                    walked = walk_slot(child, tail, next, visit);
                }
            });
            walked?;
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
