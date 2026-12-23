//! Shared document-view operations for glossary, index and citations.

use crate::api::{Error, RenderContext, Tree};
use crate::ast::extension::DeclaredSlots;
use serde_json::{Value, json};
use std::collections::HashSet;

#[path = "apparatus_output_attrs.rs"]
mod typed_attrs;
pub(super) use typed_attrs::output_attrs;

pub(super) fn ty(node: &Value) -> &str {
    node.get("type").and_then(Value::as_str).unwrap_or("")
}

pub(super) fn children(node: &Value) -> &[Value] {
    node.get("children")
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

pub(super) fn plain(nodes: &[Value]) -> String {
    super::super::standard::plain_text(nodes)
}

pub(super) fn written(nodes: &[Value]) -> String {
    super::super::standard::written_text(nodes)
}

/// A mutable document-order visit. A false result leaves the visited subtree
/// alone, including a newly replaced node. Fallback and metadata are inert.
pub(super) fn walk(view: &mut Value, visit: &mut impl FnMut(&mut Value) -> bool) {
    let declared = DeclaredSlots::of(view.get("extensions"));
    if let Some(body) = view.get_mut("children") {
        Walk { visit, declared }.descend(body, 0);
    }
}

/// The node-bearing fields of every node type, in an order that keeps the slot
/// order of each (C2-A-024). A fallback is left out: only one view is walked.
const SLOT_FIELDS: &[&str] = &[
    "children",
    "title",
    "base",
    "annotation",
    "pairs",
    "prefix",
    "locator",
    "suffix",
    "caption",
    "short",
    "columns",
    "longDescription",
    "slots",
    "metadata",
];

/// The [`SLOT_FIELDS`] among `keys` as bits: most nodes have one or none, and a lookup hashes.
fn present_fields<'k>(keys: impl Iterator<Item = &'k String>) -> u32 {
    keys.filter_map(|key| SLOT_FIELDS.iter().position(|field| field == key))
        .fold(0, |bits, at| bits | (1 << at))
}

struct Walk<'v, F> {
    visit: &'v mut F,
    declared: DeclaredSlots,
}

impl<F: FnMut(&mut Value) -> bool> Walk<'_, F> {
    fn descend(&mut self, node: &mut Value, depth: usize) {
        if depth > crate::resolve::VIEW_WALK_CAP {
            return;
        }
        if let Some(nodes) = node.as_array_mut() {
            for child in nodes {
                self.descend(child, depth + 1);
            }
            return;
        }
        if node.get("type").is_none() {
            // The object of a locator or of metadata.
            for (_, child) in node.as_object_mut().into_iter().flatten() {
                self.descend(child, depth + 1);
            }
            return;
        }
        if !(self.visit)(node) {
            return;
        }
        let mut present = node.as_object().map_or(0, |map| present_fields(map.keys()));
        while present != 0 {
            let field = SLOT_FIELDS.get(present.trailing_zeros() as usize);
            present &= present - 1;
            if field == Some(&"slots") {
                self.named_slots(node, depth + 1);
            } else if let Some(child) = field.and_then(|field| node.get_mut(*field)) {
                self.descend(child, depth + 1);
            }
        }
    }

    fn named_slots(&mut self, node: &mut Value, depth: usize) {
        if let Some(slots) = node
            .get_mut("slots")
            .and_then(|slots| slots.as_object_mut())
            && slots.len() < 2
        {
            slots
                .values_mut()
                .for_each(|nodes| self.descend(nodes, depth + 1));
            return;
        }
        let names: Vec<String> = {
            let slots = node.get("slots").and_then(|slots| slots.as_object());
            let names = slots.into_iter().flat_map(|s| s.keys().map(String::as_str));
            let extension = node.get("name").and_then(|name| name.as_str());
            let ordered = self.declared.ordered(extension.unwrap_or_default(), names);
            ordered.into_iter().map(str::to_string).collect()
        };
        for name in names {
            if let Some(nodes) = node.get_mut("slots").and_then(|s| s.get_mut(&name)) {
                self.descend(nodes, depth + 1);
            }
        }
    }
}

pub(super) fn view_ids(view: &Value) -> HashSet<String> {
    let mut ids = HashSet::new();
    let mut copy = view.clone();
    walk(&mut copy, &mut |node| {
        if let Some(id) = node.pointer("/attrs/id").and_then(Value::as_str) {
            ids.insert(id.to_string());
        }
        if ty(node) == "heading"
            && let Some(id) = node.get("generatedId").and_then(Value::as_str)
        {
            ids.insert(id.to_string());
        }
        true
    });
    ids
}

pub(super) fn fresh_id(base: &str, taken: &mut HashSet<String>) -> String {
    let mut id = base.to_string();
    let mut n = 2;
    while taken.contains(&id) {
        id = format!("{base}-{n}");
        n += 1;
    }
    taken.insert(id.clone());
    id
}

pub(super) fn attr<'a>(node: &'a Value, key: &str) -> Option<&'a str> {
    node.pointer("/attrs/keyValues")
        .and_then(Value::as_array)?
        .iter()
        .rev()
        .find_map(|pair| {
            (pair.get(0).and_then(Value::as_str) == Some(key))
                .then(|| pair.get(1).and_then(Value::as_str))
                .flatten()
        })
}

pub(super) fn core_nodes(nodes: &[Value]) -> Vec<Value> {
    fn strip(node: &Value) -> Vec<Value> {
        if ty(node) == "block_extension" {
            return core_nodes(
                node.get("fallback")
                    .and_then(Value::as_array)
                    .map_or(&[], Vec::as_slice),
            );
        }
        if ty(node) == "inline_extension" {
            if node
                .get("name")
                .and_then(Value::as_str)
                .is_some_and(|name| name.contains('.'))
            {
                return core_nodes(
                    node.get("fallback")
                        .and_then(Value::as_array)
                        .map_or(&[], Vec::as_slice),
                );
            }
            let name = node.get("name").and_then(Value::as_str).unwrap_or("");
            return vec![
                json!({"type": "span", "attrs": {"classes": [format!("ext-{name}")]},
                "children": core_nodes(children(node))}),
            ];
        }
        let mut copy = node.clone();
        if let Some(body) = copy.get_mut("children").and_then(Value::as_array_mut) {
            *body = core_nodes(body);
        }
        if let Some(slots) = copy.get_mut("slots")
            && let Some(map) = slots.as_object_mut()
        {
            for part in map.values_mut() {
                if let Some(list) = part.as_array_mut() {
                    *list = core_nodes(list);
                }
            }
        }
        vec![copy]
    }
    nodes.iter().flat_map(strip).collect()
}

pub(super) fn claim_directive(name: &str, authored: &Value, body: &[Value]) -> Value {
    let mut node = json!({"type": "block_extension", "name": name, "version": "1",
        "children": [], "slots": {"body": body}, "fallback": core_nodes(std::slice::from_ref(authored))});
    if let Some(pos) = authored.get("pos")
        && let Some(map) = node.as_object_mut()
    {
        map.insert("pos".into(), pos.clone());
    }
    node
}

pub(super) fn view(view: &Tree) -> Result<Value, Error> {
    view.value()
}

pub(super) fn finish(view: &Tree, doc: Value) -> Result<Tree, Error> {
    Tree::trusted_view(doc, view.top.clone())
}

pub(super) struct Body;
impl crate::api::extension::ArenaRenderer for Body {
    fn render_arena(
        &self,
        node: &crate::ast::Node<'_>,
        origin: &crate::html::NodeOrigin<'_, '_>,
        cx: &RenderContext<'_>,
    ) -> Result<crate::api::Output, Error> {
        self.render_owned(&origin.node(node), cx)
    }

    fn render_owned(
        &self,
        node: &crate::ast::owned::Node,
        cx: &RenderContext<'_>,
    ) -> Result<crate::api::Output, Error> {
        let crate::ast::owned::Node::BlockExtension(extension) = node else {
            return Err(Error::option("renderer", "body needs a block extension"));
        };
        let body = extension
            .slot("body")
            .map_or(&[][..], crate::ast::owned::Children::as_slice);
        Ok(cx.blocks(body))
    }
}

#[cfg(test)]
mod tests {
    use super::SLOT_FIELDS;
    use crate::api::render_view::slot_rows;

    #[test]
    fn c2_a_024_the_walked_fields_keep_the_slot_order_of_every_node_type() {
        let mut rows = 0;
        for (ty, slots) in slot_rows()["nodes"].as_object().into_iter().flatten() {
            let mut last = 0;
            for path in slots.as_array().into_iter().flatten() {
                let field = path.as_str().unwrap_or_default().split('.').next();
                if field == Some("fallback") {
                    continue;
                }
                let at = SLOT_FIELDS.iter().position(|f| Some(*f) == field);
                assert!(at.is_some_and(|at| at >= last), "{ty}: {path}");
                last = at.unwrap_or(last);
                rows += 1;
            }
        }
        assert!(rows > 100);
    }
}
