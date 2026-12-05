//! C2-T-054: the transient resolved view before document transforms and HTML.

use super::{Carve, Error, Input, Options, Tree};
use crate::ast::{self, Node};
use crate::hash::AddrMap;
use serde_json::Value;
use std::sync::OnceLock;

/// `renderView`: the resolved tree before document transforms and HTML (C2-T-054).
///
/// # Errors
///
/// The same input and option errors as [`super::parse`].
pub fn render_view<'a>(input: impl Into<Input<'a>>, opts: &Options) -> Result<Value, Error> {
    Carve::new().render_view(input, opts)
}

impl Carve {
    /// Returns the resolved render view with admitted snippet-copy origins.
    ///
    /// The returned JSON tree is transient. Its `origin` fields are not fields
    /// of an interchange tree and must not be passed to a tree reader or writer.
    ///
    /// # Errors
    ///
    /// The same input and option errors as [`Self::parse`].
    pub fn render_view<'a>(
        &self,
        input: impl Into<Input<'a>>,
        opts: &Options,
    ) -> Result<Value, Error> {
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
    pub fn render_view_tree(&self, tree: &Tree, opts: &Options) -> Result<Value, Error> {
        super::options::validate_id_prefix(opts)?;
        let source_len = usize::try_from(tree.document().src_byte_length.unwrap_or(0)).unwrap_or(0);
        self.render_view_tree_inner(tree, opts, source_len)
    }

    fn render_view_tree_inner(
        &self,
        tree: &Tree,
        opts: &Options,
        source_len: usize,
    ) -> Result<Value, Error> {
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
                view_value(&doc)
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
