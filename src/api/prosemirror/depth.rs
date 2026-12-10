//! The nesting bound of a ProseMirror document, checked before the bridge recurses.

use super::{PmNode, ProseMirrorInput};
use crate::api::{Error, TreeError, TreeErrorReason};
use crate::import::MAX_FOREIGN_DEPTH;

/// C2-A-171: the deepest foreign tree an import reads, in ProseMirror nodes.
const MAX_NODE_DEPTH: usize = MAX_FOREIGN_DEPTH;
/// The JSON nesting that bound allows: a node and its `content` array per
/// level, with room for marks, attributes and a carried Carve node.
const MAX_JSON_DEPTH: usize = 4 * MAX_FOREIGN_DEPTH;

fn too_deep() -> Error {
    Error::Tree(TreeError::new(
        "",
        TreeErrorReason::TooDeep,
        format!("ProseMirror input exceeds the engine tree depth limit of {MAX_NODE_DEPTH}"),
    ))
}

/// Refuses JSON text nested past the bound before it is decoded.
pub(super) fn check_text(json: &str) -> Result<(), Error> {
    match crate::tree_number::scan(json, MAX_JSON_DEPTH, |_| false) {
        crate::tree_number::Scan::Deep => Err(too_deep()),
        _ => Ok(()),
    }
}

/// Refuses a decoded document whose nodes or JSON nest past the bound. Nodes
/// nest only through the `content` arrays of nodes; attributes and marks hold
/// values, not nodes, whatever their keys.
pub(super) fn check_value(doc: &ProseMirrorInput<'_>) -> Result<(), Error> {
    let ProseMirrorInput::Value(doc) = *doc else {
        return Ok(());
    };
    // (value, JSON depth, node depth, on the node path)
    let mut pending = vec![(doc, 1usize, 1usize, true)];
    while let Some((value, json, nodes, node)) = pending.pop() {
        if json > MAX_JSON_DEPTH || nodes > MAX_NODE_DEPTH {
            return Err(too_deep());
        }
        if let Some(items) = value.as_array() {
            pending.extend(items.iter().map(|v| (v, json + 1, nodes, node)));
        } else if let Some(map) = value.as_object() {
            for (key, v) in map {
                let content = node && key == "content";
                pending.push((v, json + 1, nodes + usize::from(content), content));
            }
        }
    }
    Ok(())
}

/// Checks a typed editor tree before its recursive JSON encoding.
pub(super) fn check_node(doc: &PmNode) -> Result<(), Error> {
    let mut pending = vec![(doc, 1usize, 1usize)];
    while let Some((node, json_depth, node_depth)) = pending.pop() {
        if json_depth > MAX_JSON_DEPTH || node_depth > MAX_NODE_DEPTH {
            return Err(too_deep());
        }
        if let Some(attrs) = &node.attrs {
            for value in attrs.values() {
                check_attribute(value, json_depth + 2)?;
            }
        }
        if let Some(marks) = &node.marks {
            for mark in marks {
                if let Some(attrs) = &mark.attrs {
                    for value in attrs.values() {
                        check_attribute(value, json_depth + 4)?;
                    }
                }
            }
        }
        if let Some(children) = &node.content {
            pending.extend(
                children
                    .iter()
                    .map(|child| (child, json_depth + 2, node_depth + 1)),
            );
        }
    }
    Ok(())
}

fn check_attribute(value: &serde_json::Value, depth: usize) -> Result<(), Error> {
    let mut pending = vec![(value, depth)];
    while let Some((value, depth)) = pending.pop() {
        if depth > MAX_JSON_DEPTH {
            return Err(too_deep());
        }
        if let Some(map) = value.as_object() {
            pending.extend(map.values().map(|value| (value, depth + 1)));
        } else if let Some(items) = value.as_array() {
            pending.extend(items.iter().map(|value| (value, depth + 1)));
        }
    }
    Ok(())
}
