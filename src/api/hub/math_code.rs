//! carve-js#5935: math glued to a code span has no spelling, so the import
//! keeps 0.1's braced comment between them. Port of carve-js 9e3dce9e
//! (`import/src/gfm-math-code.ts`).

use crate::import::value::{Value, obj};

/// Puts an empty braced comment between each math node and a code node that
/// directly follows it, at any depth.
pub(super) fn separate(nodes: &mut [Value]) {
    let mut pending: Vec<&mut Value> = nodes.iter_mut().collect();
    while let Some(node) = pending.pop() {
        match node {
            Value::Object(map) => {
                if let Some(Value::Array(children)) = map.get_mut("children") {
                    separate_children(children);
                }
                pending.extend(map.values_mut().filter(|v| v.is_object() || v.is_array()));
            }
            Value::Array(items) => pending.extend(items.iter_mut()),
            _ => {}
        }
    }
}

fn separate_children(children: &mut Vec<Value>) {
    let glued = |pair: &[Value]| matches!(pair, [before, after] if kind(before) == Some("math") && kind(after) == Some("code"));
    if !children.windows(2).any(glued) {
        return;
    }
    let mut separated = Vec::with_capacity(children.len() + 1);
    for child in children.drain(..) {
        if kind(&child) == Some("code") && separated.last().and_then(kind) == Some("math") {
            separated.push(obj! {"type" => "comment", "form" => "braced", "value" => ""});
        }
        separated.push(child);
    }
    *children = separated;
}

fn kind(node: &Value) -> Option<&str> {
    node.get("type").and_then(Value::as_str)
}
