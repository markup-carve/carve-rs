//! Shared document-view operations for glossary, index and citations.

use crate::api::extension::places::{PlaceRenderer, Places, needs_block, slot};
use crate::api::json_payload::{block_extension, copy_nodes};
use crate::api::{Error, RenderContext, Tree};
use crate::ast::extension::DeclaredSlots;
use crate::ast::owned;
use crate::ast::preorder::reverse_from;
use serde_json::{Map, Value};
use std::collections::HashSet;

#[path = "apparatus_output_attrs.rs"]
mod typed_attrs;
pub(super) use typed_attrs::output_attrs;

pub(super) fn ty(node: &Value) -> &str {
    node.get("type")
        .and_then(|name| name.as_str())
        .unwrap_or("")
}

pub(super) fn children(node: &Value) -> &[Value] {
    node.get("children")
        .and_then(|nodes| nodes.as_array())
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
    walk_files(view, &mut |node, _| visit(node));
}

/// [`walk`] with the file of each node: 0 is the document, and each include that the walk enters is the next number.
/// The open values wait in a list: the tree of a chain of includes nests past the depth of one file.
pub(super) fn walk_files(view: &mut Value, visit: &mut impl FnMut(&mut Value, usize) -> bool) {
    let declared = DeclaredSlots::of(view.get("extensions"));
    let mut includes = 0;
    let mut open = Vec::new();
    open.extend(view.get_mut("children").map(|body| (body, 0)));
    while let Some((value, file)) = open.pop() {
        let is_node = value.get("type").is_some();
        if is_node && !visit(value, file) {
            continue;
        }
        let file = if is_node && ty(value) == "include" {
            includes += 1;
            includes
        } else {
            file
        };
        let first = open.len();
        match value {
            Value::Array(nodes) => open.extend(nodes.iter_mut().map(|node| (node, file))),
            Value::Object(map) => {
                if is_node {
                    fields(map, &declared, &mut |value| open.push((value, file)));
                } else {
                    // The object of a locator or of metadata.
                    open.extend(map.values_mut().map(|value| (value, file)));
                }
            }
            _ => {}
        }
        reverse_from(&mut open, first);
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

/// Gives `f` the values of the [`SLOT_FIELDS`] of a node in their order, each named slot in its declared order.
fn fields<'v>(
    map: &'v mut Map<String, Value>,
    declared: &DeclaredSlots,
    f: &mut impl FnMut(&'v mut Value),
) {
    let extension = map.contains_key("slots").then(|| map.get("name").cloned());
    let mut present: Vec<_> = map
        .iter_mut()
        .filter(|(_, value)| value.is_array() || value.is_object())
        .filter_map(|(key, value)| {
            Some((SLOT_FIELDS.iter().position(|field| field == key)?, value))
        })
        .collect();
    present.sort_unstable_by_key(|(at, _)| *at);
    for (at, value) in present {
        if SLOT_FIELDS.get(at) != Some(&"slots") {
            f(value);
            continue;
        }
        let Some(slots) = value.as_object_mut() else {
            continue;
        };
        let name = extension.as_ref().and_then(|name| name.as_ref()?.as_str());
        let order: Vec<String> = declared
            .ordered(name.unwrap_or_default(), slots.keys().map(String::as_str))
            .into_iter()
            .map(str::to_string)
            .collect();
        let mut named: Vec<_> = slots
            .iter_mut()
            .filter_map(|(key, value)| Some((order.iter().position(|name| name == key)?, value)))
            .collect();
        named.sort_unstable_by_key(|(at, _)| *at);
        for (_, value) in named {
            f(value);
        }
    }
}

pub(super) fn view_ids(view: &Value) -> HashSet<String> {
    let mut ids = HashSet::new();
    let mut open: Vec<_> = view.get("children").into_iter().collect();
    while let Some(value) = open.pop() {
        if let Some(items) = value.as_array() {
            open.extend(items);
            continue;
        }
        let Some(map) = value.as_object() else {
            continue;
        };
        if !map.contains_key("type") {
            open.extend(map.values());
            continue;
        }
        let id = value.pointer("/attrs/id").and_then(Value::as_str);
        ids.extend(id.map(str::to_string));
        if ty(value) == "heading" {
            let id = value.get("generatedId").and_then(Value::as_str);
            ids.extend(id.map(str::to_string));
        }
        // C2-H-024: an id in the value of a snippet definition is not reserved.
        if ty(value) == "snippet_definition" {
            continue;
        }
        for (_, inner) in map
            .iter()
            .filter(|(key, _)| SLOT_FIELDS.contains(&key.as_str()))
        {
            // The names of the slots are no fields, so the lists open here.
            match inner.as_object().filter(|_| inner.get("type").is_none()) {
                Some(lists) => open.extend(lists.values()),
                None => open.push(inner),
            }
        }
    }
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

/// C2-X-022: a copy of `nodes` with each extension in its core form.
pub(super) fn core_nodes(nodes: &[Value]) -> Vec<Value> {
    if !nodes.iter().any(holds_extension) {
        return copy_nodes(nodes);
    }
    let core = owned::nodes_from(copy_nodes(nodes)).and_then(|mut nodes| {
        super::core_fallback::lower(&mut nodes);
        nodes.iter().map(owned::node_to_value).collect()
    });
    core.unwrap_or_else(|_| copy_nodes(nodes))
}

fn holds_extension(value: &Value) -> bool {
    let mut open = vec![value];
    while let Some(value) = open.pop() {
        if let Some(items) = value.as_array() {
            open.extend(items);
        } else if let Some(map) = value.as_object() {
            if super::is_extension(map) {
                return true;
            }
            let inner = map.iter().filter(|(key, _)| super::descends(key, false));
            open.extend(inner.map(|(_, child)| child));
        }
    }
    false
}

/// A copy of content without its ids, which stay where it was written (C2-X-055).
pub(super) fn without_ids(mut nodes: Vec<Value>) -> Vec<Value> {
    let mut open: Vec<_> = nodes.iter_mut().collect();
    while let Some(value) = open.pop() {
        if value.is_array() {
            open.extend(value.as_array_mut().into_iter().flatten());
        } else if let Some(map) = value.as_object_mut() {
            if let Some(attrs) = map.get_mut("attrs").and_then(|attrs| attrs.as_object_mut()) {
                attrs.remove("id");
                if attrs.is_empty() {
                    map.remove("attrs");
                }
            }
            let inner = map
                .iter_mut()
                .filter(|(key, _)| super::descends(key, false));
            open.extend(inner.map(|(_, child)| child));
        }
    }
    nodes
}

pub(super) fn claim_directive(name: &str, authored: &Value, body: Value) -> Value {
    let fallback = core_nodes(std::slice::from_ref(authored));
    let mut node = block_extension(name, [("body", vec![body])], fallback);
    if let Some(pos) = authored.get("pos") {
        node.insert("pos".into(), pos.clone());
    }
    node.into()
}

pub(super) fn view(view: &Tree) -> Result<Value, Error> {
    view.value()
}

pub(super) fn finish(view: &Tree, doc: Value) -> Result<Tree, Error> {
    Tree::trusted_view(doc, view.top.clone())
}

pub(super) struct Body;
impl PlaceRenderer for Body {
    fn render<'n, 'a>(
        &self,
        node: &'n crate::ast::Node<'a>,
        _origin: &crate::html::NodeOrigin<'_, '_>,
        places: &Places<'n, 'a>,
        _cx: &RenderContext<'_>,
    ) -> Result<crate::api::Output, Error> {
        needs_block(node, "body")?;
        Ok(places.blocks(slot(node, "body").unwrap_or_default(), None))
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
