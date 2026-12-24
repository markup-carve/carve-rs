//! Code glued to math or to raw HTML joins its backtick run, so the import keeps
//! 0.1's braced comment between them (carve-js#5935, carve#8604).

use crate::import::value::{Value, obj};
use crate::write::visible_attributes;

/// Puts an empty braced comment between two sibling spans whose backtick runs would
/// join, in every slot and at any depth.
pub(super) fn separate(nodes: &mut [Value]) {
    let mut pending: Vec<&mut Value> = nodes.iter_mut().collect();
    while let Some(node) = pending.pop() {
        match node {
            Value::Object(map) => {
                pending.extend(map.values_mut().filter(|v| v.is_object() || v.is_array()));
            }
            // Every list of inline nodes, a title as much as `children` (carve-js#6813).
            Value::Array(items) => {
                separate_children(items);
                pending.extend(items.iter_mut());
            }
            _ => {}
        }
    }
}

fn separate_children(children: &mut Vec<Value>) {
    let glued = |pair: &[Value]| matches!(pair, [before, after] if runs_join(before, after));
    if !children.windows(2).any(glued) {
        return;
    }
    let mut separated = Vec::with_capacity(children.len() + 1);
    for child in children.drain(..) {
        if separated
            .last()
            .is_some_and(|before| runs_join(before, &child))
        {
            separated.push(obj! {"type" => "comment", "form" => "braced", "value" => ""});
        }
        separated.push(child);
    }
    *children = separated;
}

/// Two code spans stay together, as C2-W-112 rules; written attributes already part two runs.
fn runs_join(before: &Value, after: &Value) -> bool {
    matches!(
        (kind(before), kind(after)),
        (Some("code" | "math"), Some("raw_inline")) | (Some("math"), Some("code"))
    ) && visible_attributes(before).is_empty()
}

fn kind(node: &Value) -> Option<&str> {
    node.get("type").and_then(Value::as_str)
}
