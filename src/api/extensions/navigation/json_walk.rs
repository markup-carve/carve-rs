//! Walks of a tree in JSON form in document order. The open values wait in a `Vec`: a chain of includes nests past the
//! depth of one file, and the host sizes the stack on WASM.

use super::tree::Place;
use crate::ast::preorder::reverse_from;
use crate::hash::AddrMap;
use serde_json::{Map, Value};

type Nodes = Vec<Value>;

/// Whether the walks leave this field out.
fn is_inert(key: &str) -> bool {
    matches!(key, "source" | "payload" | "props" | "pos" | "attrs")
}

/// Calls `f` with each node below `value` outside the fallbacks, before the nodes in it.
pub(super) fn visit(value: &mut Value, f: &mut impl FnMut(&mut Map<String, Value>)) {
    let mut open = vec![value];
    while let Some(value) = open.pop() {
        let first = open.len();
        if value.is_array() {
            open.extend(value.as_array_mut().into_iter().flatten());
        } else if let Some(map) = value.as_object_mut() {
            if map.contains_key("type") {
                f(map);
            }
            let inner = map.iter_mut();
            let inner = inner.filter(|(key, _)| !is_inert(key) && *key != "fallback");
            open.extend(inner.map(|(_, child)| child));
        }
        reverse_from(&mut open, first);
    }
}

/// [`visit`] of a tree that stays as it is.
pub(super) fn visit_read(value: &Value, f: &mut impl FnMut(&Map<String, Value>)) {
    let mut open = vec![value];
    while let Some(value) = open.pop() {
        let first = open.len();
        if let Some(items) = value.as_array() {
            open.extend(items);
        } else if let Some(map) = value.as_object() {
            if map.contains_key("type") {
                f(map);
            }
            let inner = map.iter();
            let inner = inner.filter(|(key, _)| !is_inert(key) && *key != "fallback");
            open.extend(inner.map(|(_, child)| child));
        }
        reverse_from(&mut open, first);
    }
}

/// What stands around an item: the types of the nodes, outermost first.
pub(super) struct Around<'v> {
    types: Vec<&'v str>,
    pub(super) place: Place,
}

impl<'v> std::ops::Deref for Around<'v> {
    type Target = [&'v str];

    fn deref(&self) -> &Self::Target {
        &self.types
    }
}

/// Puts the nodes that `f` gives for a list item in its place. `f` gets what stands around the item too, and is not
/// called for the nodes it gives.
pub(super) fn rewrite(value: &mut Value, f: &mut impl FnMut(&Value, &Around<'_>) -> Option<Nodes>) {
    let mut replaced = replacements(value, f);
    let mut open = vec![value];
    while !replaced.is_empty()
        && let Some(value) = open.pop()
    {
        if value.is_array() {
            let items = value.as_array_mut().into_iter();
            items.for_each(|items| replace_in(items, &mut replaced, &mut open));
        } else if let Some(map) = value.as_object_mut() {
            let inner = map.iter_mut().filter(|(key, _)| !is_inert(key));
            open.extend(inner.map(|(_, child)| child));
        }
    }
}

/// The nodes for the list items to replace, by the address of each item.
type Replaced = AddrMap<usize, Nodes>;

fn addr(item: &Value) -> usize {
    std::ptr::from_ref(item).addr()
}

fn replacements(
    value: &Value,
    f: &mut impl FnMut(&Value, &Around<'_>) -> Option<Nodes>,
) -> Replaced {
    let mut replaced = Replaced::default();
    let mut around = Around {
        types: Vec::new(),
        place: Place::Shown,
    };
    let mut open = vec![(value, 0, false, Place::Shown)];
    while let Some((value, level, is_item, place)) = open.pop() {
        around.types.truncate(level);
        around.place = place;
        if is_item && let Some(nodes) = f(value, &around) {
            replaced.insert(addr(value), nodes);
            continue;
        }
        let first = open.len();
        if let Some(items) = value.as_array() {
            open.extend(items.iter().map(|item| (item, level, true, place)));
        } else if let Some(map) = value.as_object() {
            let ty = map.get("type").and_then(|ty| ty.as_str());
            around.types.push(ty.unwrap_or_default());
            let inner = map.iter().filter(|(key, _)| !is_inert(key));
            open.extend(inner.map(|(key, child)| {
                // A slot may have the name `fallback` too, in a map without a type.
                let place = if ty.is_some() && key == "fallback" {
                    Place::Fallback
                } else {
                    place
                };
                (child, level + 1, false, place)
            }));
        }
        reverse_from(&mut open, first);
    }
    replaced
}

/// Replaces the items of one list, and opens the ones that stay.
fn replace_in<'v>(
    items: &'v mut Vec<Value>,
    replaced: &mut Replaced,
    open: &mut Vec<&'v mut Value>,
) {
    let found: Vec<_> = items
        .iter()
        .map(|item| replaced.remove(&addr(item)))
        .collect();
    if found.iter().all(Option::is_none) {
        open.extend(items);
        return;
    }
    let mut stays = Vec::with_capacity(items.len());
    for (item, nodes) in std::mem::take(items).into_iter().zip(found) {
        let is_kept = nodes.is_none();
        match nodes {
            Some(nodes) => items.extend(nodes),
            None => items.push(item),
        }
        stays.resize(items.len(), is_kept);
    }
    let kept = items.iter_mut().zip(stays).filter(|(_, stays)| *stays);
    open.extend(kept.map(|(item, _)| item));
}

#[cfg(test)]
mod tests {
    use super::{Place, rewrite, visit, visit_read};
    use serde_json::{Value, json};

    fn tree() -> Value {
        json!({"type": "document", "children": [
            {"type": "a", "children": [{"type": "x", "n": 1}, {"type": "b", "fallback": [{"type": "x", "n": 2}]}]},
            {"type": "x", "n": 3, "children": [{"type": "x", "n": 4}]},
            {"type": "c", "attrs": [{"type": "x", "n": 5}], "children": [{"type": "x", "n": 6}]}
        ]})
    }

    #[test]
    fn a_rewrite_replaces_in_document_order_and_skips_what_it_gives() {
        let mut doc = tree();
        let mut seen = Vec::new();
        rewrite(&mut doc, &mut |node, around| {
            let n = node.get("n").and_then(Value::as_u64)?;
            seen.push((n, around.join(" ")));
            Some((0..n % 3).map(|_| json!({"type": "x", "new": n})).collect())
        });
        let around = ["document a", "document a b", "document", "document c"];
        assert_eq!(
            seen,
            [1, 2, 3, 6]
                .into_iter()
                .zip(around.map(str::to_string))
                .collect::<Vec<_>>()
        );
        assert_eq!(
            doc,
            json!({"type": "document", "children": [
                {"type": "a", "children": [
                    {"type": "x", "new": 1},
                    {"type": "b", "fallback": [{"type": "x", "new": 2}, {"type": "x", "new": 2}]}
                ]},
                {"type": "c", "attrs": [{"type": "x", "n": 5}], "children": []}
            ]})
        );
    }

    #[test]
    fn only_the_fallback_of_a_node_is_a_fallback() {
        let mut doc = json!({"type": "document", "children": [{
            "type": "b",
            "fallback": [{"type": "x", "children": [{"type": "x"}]}],
            "slots": {"fallback": [{"type": "y"}], "type": [{"type": "y"}]}
        }]});
        let mut seen = Vec::new();
        rewrite(&mut doc, &mut |node, around| {
            let is_fallback = around.place == Place::Fallback;
            seen.push((node["type"].to_string(), is_fallback));
            None
        });
        let expected = [
            ("b", false),
            ("x", true),
            ("x", true),
            ("y", false),
            ("y", false),
        ];
        let expected = expected.map(|(name, at)| (format!("\"{name}\""), at));
        assert_eq!(seen, expected);
    }

    #[test]
    fn a_visit_leaves_fallbacks_and_attributes_out() {
        let mut doc = tree();
        let mut read = Vec::new();
        visit_read(&doc, &mut |map| {
            read.extend(map.get("n").and_then(Value::as_u64));
        });
        assert_eq!(read, [1, 3, 4, 6]);
        let mut changed = Vec::new();
        visit(&mut doc, &mut |map| {
            changed.extend(map.remove("n").and_then(|n| n.as_u64()));
        });
        assert_eq!(changed, read);
    }
}
