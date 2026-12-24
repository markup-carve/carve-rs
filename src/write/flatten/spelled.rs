//! The nodes of a slot as JSON nodes of the copy.

use super::{Out, one_line};
use crate::view::V;
use crate::write::node::{s, text};
use serde_json::{Map, Value, json};

pub(super) fn with_children(node: V<'_>, nodes: Value) -> Value {
    let mut map = Map::new();
    node.each(&mut |key, field| {
        if key != "children" {
            map.insert(key.to_string(), field.to_value());
        }
    });
    map.insert("children".into(), nodes);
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
    };
    Value::Array(content.iter().map(node).collect())
}
