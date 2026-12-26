//! The nodes of a slot as JSON nodes of the copy.

use super::cell_marks::ruby_pairs;
use super::{Out, one_line};
use crate::ast::NodeKind;
use crate::hash::AddrSet;
use crate::view::V;
use crate::write::node::{id, kind, s, text};
use serde_json::{Map, Value, json};

/// Whether a full reference in a cell spells `key`. C2-B-169: the cell takes the backslash that escapes a pipe.
fn has_full_label(key: &str) -> bool {
    !crate::label_keys::unspellable_key(key)
        && !key
            .match_indices('|')
            .any(|(at, _)| crate::pair_marks::escaped(key, at))
}

/// The JSON of `node` with `nodes` in its field `name`, and [`kept`] in the others.
pub(super) fn with_field(node: V<'_>, name: &str, nodes: Value, past: &AddrSet<usize>) -> Value {
    let mut map = Map::new();
    node.each(&mut |key, field| {
        if key != name {
            map.insert(key.to_string(), kept(field, past));
        }
    });
    map.insert(name.into(), nodes);
    map.into()
}

/// The JSON of `node` with a soft break, which a cell writes as a space, in place of each hard break in `past`.
fn kept(node: V<'_>, past: &AddrSet<usize>) -> Value {
    if past.is_empty() || !node.may_hold_nodes() {
        return node.to_value();
    }
    if let Some(items) = node.as_array() {
        return items.iter().map(|item| kept(item, past)).collect();
    }
    if past.contains(&id(node)) {
        return json!({ "type": "soft_break" });
    }
    let mut map = Map::new();
    node.each(&mut |key, field| {
        map.insert(key.to_string(), kept(field, past));
    });
    map.into()
}

pub(super) fn spelled(content: &[Out<'_>], past: &AddrSet<usize>) -> Value {
    let node = |out: &Out<'_>| match out {
        Out::Text(value) => json!({ "type": "text", "value": value }),
        Out::Break => json!({ "type": "soft_break" }),
        Out::Kept(node) => kept(*node, past),
        Out::Raw(node) => {
            let format = s(*node, "format").unwrap_or("");
            json!({ "type": "raw_inline", "format": format, "value": one_line(text(*node)) })
        }
        Out::Parent(node, inner) => with_field(*node, "children", spelled(inner, past), past),
        Out::Part {
            node,
            content,
            first,
        } => {
            let mut part = with_field(*node, "children", spelled(content, past), past);
            if let Some(map) = part.as_object_mut() {
                // The part does not stand at the range of the mark.
                map.remove("pos");
                // The text of a part is not the label of a collapsed or shortcut reference. A key that no full
                // label of a cell spells keeps its form.
                if kind(*node) == NodeKind::Link && s(*node, "key").is_some_and(has_full_label) {
                    map.insert("refForm".into(), "full".into());
                }
                let attrs = map.get_mut("attrs").and_then(|a| a.as_object_mut());
                // An id names one element.
                let emptied = attrs
                    .filter(|_| !first)
                    .is_some_and(|attrs| attrs.remove("id").is_some() && attrs.is_empty());
                if emptied {
                    map.remove("attrs");
                }
            }
            part
        }
        Out::Ruby(node, bases) => {
            let pairs = ruby_pairs(*node).iter().zip(bases);
            let pairs = pairs.map(|(pair, base)| match base {
                Some(base) => with_field(pair, "base", spelled(base, past), past),
                None => kept(pair, past),
            });
            let mut ruby = with_field(*node, "pairs", pairs.collect(), past);
            if let Some(map) = ruby.as_object_mut() {
                map.remove("pos");
            }
            ruby
        }
    };
    Value::Array(content.iter().map(node).collect())
}
