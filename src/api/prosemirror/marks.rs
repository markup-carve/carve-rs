//! ProseMirror permits one mark of each type on a text range.

use serde_json::{Map, Value};

type Node = Map<String, Value>;

pub(super) fn unique(marks: &[Node]) -> Vec<Node> {
    let mut out = Vec::with_capacity(marks.len());
    for mark in marks {
        let name = mark_name(mark);
        if !out.iter().any(|existing| mark_name(existing) == name) {
            out.push(mark.clone());
        }
    }
    out
}

fn mark_name(mark: &Node) -> Option<&str> {
    mark.get("type").and_then(|value| value.as_str())
}
