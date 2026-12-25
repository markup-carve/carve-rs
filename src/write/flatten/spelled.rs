//! The nodes of a slot as JSON nodes of the copy.

use super::{Out, one_line, ruby_pairs};
use crate::ast::NodeKind;
use crate::view::V;
use crate::write::node::{kind, s, text};
use serde_json::{Map, Value, json};

pub(super) fn with_children(node: V<'_>, nodes: Value) -> Value {
    with_field(node, "children", nodes)
}

/// Whether a full reference in a cell spells `key`. C2-B-169: the cell takes the backslash that escapes a pipe.
fn has_full_label(key: &str) -> bool {
    !crate::import::unspellable_key(key)
        && !key
            .match_indices('|')
            .any(|(at, _)| crate::pair_marks::escaped(key, at))
}

fn with_field(node: V<'_>, name: &str, nodes: Value) -> Value {
    let mut map = Map::new();
    node.each(&mut |key, field| {
        if key != name {
            map.insert(key.to_string(), field.to_value());
        }
    });
    map.insert(name.into(), nodes);
    Value::Object(map)
}

pub(super) fn spelled(content: &[Out<'_>]) -> Value {
    let node = |out: &Out<'_>| match out {
        Out::Text(value) => json!({ "type": "text", "value": value }),
        Out::Break => json!({ "type": "soft_break" }),
        Out::Kept(node) => node.to_value(),
        Out::Raw(node) => {
            let format = s(*node, "format").unwrap_or("");
            json!({ "type": "raw_inline", "format": format, "value": one_line(text(*node)) })
        }
        Out::Parent(node, inner) => with_children(*node, spelled(inner)),
        Out::Part {
            node,
            content,
            first,
        } => {
            let mut part = with_children(*node, spelled(content));
            if let Some(map) = part.as_object_mut() {
                // The part does not stand at the range of the mark.
                map.remove("pos");
                // The text of a part is not the label of a collapsed or shortcut reference. A key that no full
                // label of a cell spells keeps its form.
                let key = map.get("key").and_then(Value::as_str);
                if kind(*node) == NodeKind::Link && key.is_some_and(has_full_label) {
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
                Some(base) => with_field(pair, "base", spelled(base)),
                None => pair.to_value(),
            });
            let mut ruby = with_field(*node, "pairs", pairs.collect());
            if let Some(map) = ruby.as_object_mut() {
                map.remove("pos");
            }
            ruby
        }
    };
    Value::Array(content.iter().map(node).collect())
}
