//! A Djot collapsed reference can retain its link but lose the key of its label.
//! Compare against the final source after the writer's repair passes have settled.

use crate::api::Entry;
use crate::import::value::Value as ImportedValue;
use serde_json::Value;

pub(super) struct CollapsedKey {
    path: String,
    key: String,
}

pub(super) fn collapsed_keys(tree: &ImportedValue) -> Vec<CollapsedKey> {
    let mut found = Vec::new();
    let mut pending = vec![(tree, String::new())];
    while let Some((node, path)) = pending.pop() {
        if node.get("type").and_then(ImportedValue::as_str) == Some("link")
            && node.get("refForm").and_then(ImportedValue::as_str) == Some("collapsed")
            && let Some(key) = node.get("key").and_then(ImportedValue::as_str)
        {
            found.push(CollapsedKey {
                path: format!("{path}/key"),
                key: key.to_string(),
            });
        }
        match node {
            ImportedValue::Object(fields) => {
                for (name, value) in fields.iter().rev() {
                    if matches!(value, ImportedValue::Object(_) | ImportedValue::Array(_)) {
                        let name = name.as_str().replace('~', "~0").replace('/', "~1");
                        pending.push((value, format!("{path}/{name}")));
                    }
                }
            }
            ImportedValue::Array(items) => {
                for (index, value) in items.iter().enumerate().rev() {
                    if matches!(value, ImportedValue::Object(_) | ImportedValue::Array(_)) {
                        pending.push((value, format!("{path}/{index}")));
                    }
                }
            }
            _ => {}
        }
    }
    found
}

pub(super) fn missing(keys: Vec<CollapsedKey>, source: &str, existing: &[Entry]) -> Vec<Entry> {
    if keys.is_empty() {
        return Vec::new();
    }
    let Some(readback) = crate::write::parse_plain(source) else {
        return Vec::new();
    };
    keys.into_iter()
        .filter(|CollapsedKey { path, key }| {
            let parent = path.strip_suffix("/key").unwrap_or_default();
            let same_link = readback
                .pointer(parent)
                .and_then(|node| node.get("type"))
                .and_then(Value::as_str)
                == Some("link");
            same_link && readback.pointer(path).and_then(Value::as_str) != Some(key)
        })
        .filter(|CollapsedKey { path, .. }| {
            !existing.iter().any(|entry| {
                entry.code == "field-unspellable" && entry.path.as_deref() == Some(path)
            })
        })
        .map(|CollapsedKey { path, .. }| Entry {
            code: "field-unspellable".into(),
            severity: "warning".into(),
            channel: "render-loss".into(),
            message: "Carve source cannot spell field key of a link node here".into(),
            path: Some(path),
            range: None,
            file: None,
            foreign_type: None,
            included_by: Vec::new(),
            mark: crate::api::WriterMark::None,
            assessment: None,
        })
        .collect()
}
