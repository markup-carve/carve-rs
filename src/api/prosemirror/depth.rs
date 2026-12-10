//! The nesting bound of a ProseMirror document, checked before the bridge recurses.

use serde_json::Value;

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

/// Refuses a document whose nodes or JSON nest past the bound. Only the
/// `content` arrays nest nodes; objects in attributes and marks do not.
pub(super) fn check_value(doc: &Value) -> Result<(), Error> {
    // (value, JSON depth, node depth)
    let mut pending = vec![(doc, 1usize, 1usize)];
    while let Some((value, json, nodes)) = pending.pop() {
        if json > MAX_JSON_DEPTH {
            return Err(too_deep());
        }
        match value {
            Value::Array(items) => pending.extend(items.iter().map(|v| (v, json + 1, nodes))),
            Value::Object(map) => {
                if nodes > MAX_NODE_DEPTH {
                    return Err(too_deep());
                }
                for (key, v) in map {
                    pending.push((v, json + 1, nodes + usize::from(key == "content")));
                }
            }
            _ => {}
        }
    }
    Ok(())
}
