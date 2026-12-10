//! ProseMirror permits one mark of each type on a text range.

use serde_json::{Map, Value};

pub(super) fn unique(marks: &[Map<String, Value>]) -> Vec<Map<String, Value>> {
    let mut out = Vec::with_capacity(marks.len());
    for mark in marks {
        let name = mark.get("type").and_then(Value::as_str);
        if !out.iter().any(|existing: &Map<String, Value>| {
            existing.get("type").and_then(Value::as_str) == name
        }) {
            out.push(mark.clone());
        }
    }
    out
}
