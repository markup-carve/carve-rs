//! Attribute losses and missing boundaries in a supplied run of empty code.

use super::node::{for_each_slot, kind, pointer, text, trees_equal};
use super::{Entry, V, in_document_order, loss_entry, parse_plain};
use crate::ast::NodeKind;
use crate::view::Arr;
use std::collections::HashSet;

pub(super) fn reconcile(doc: V<'_>, source: &str, entries: Vec<Entry>) -> Vec<Entry> {
    if !entries
        .iter()
        .any(|entry| entry.code == "structure-unspellable" || entry.code == "field-unspellable")
        || !source.contains("``")
    {
        return entries;
    }
    let Some(readback) = parse_plain(source) else {
        return entries;
    };
    let read = V::Json(&readback);
    let mut pending = vec![(doc, String::new())];
    let mut replaced = HashSet::new();
    let mut added = Vec::new();
    while let Some((parent, path)) = pending.pop() {
        for_each_slot(parent, false, &mut |slot, step, single| {
            let base = format!("{path}/{step}");
            if !single {
                reconcile_slot(read, slot, &base, &mut replaced, &mut added);
            }
            for (at, node) in slot.iter().enumerate() {
                let child = if single {
                    base.clone()
                } else {
                    format!("{base}/{at}")
                };
                pending.push((node, child));
            }
        });
    }
    if replaced.is_empty() {
        return entries;
    }
    let mut needed: HashSet<_> = added
        .iter()
        .filter_map(|entry| {
            Some((
                entry.code.as_str().to_string(),
                entry.path.as_ref()?.clone(),
            ))
        })
        .collect();
    let mut complete: Vec<_> = entries
        .into_iter()
        .filter(|entry| {
            let Some(path) = entry.path.as_deref() else {
                return true;
            };
            let node_path = path
                .strip_suffix("/attrs")
                .or_else(|| path.strip_suffix("/value"))
                .unwrap_or(path);
            if !replaced.contains(node_path)
                || !matches!(
                    entry.code.as_str(),
                    "structure-unspellable" | "field-unspellable"
                )
            {
                return true;
            }
            needed.remove(&(entry.code.as_str().to_string(), path.to_string()))
        })
        .collect();
    complete.extend(added.into_iter().filter(|entry| {
        entry
            .path
            .as_ref()
            .is_some_and(|path| needed.remove(&(entry.code.as_str().to_string(), path.clone())))
    }));
    in_document_order(doc, complete)
}

fn reconcile_slot(
    read: V<'_>,
    slot: Arr<'_>,
    base: &str,
    replaced: &mut HashSet<String>,
    added: &mut Vec<Entry>,
) {
    let nodes: Vec<_> = slot.iter().collect();
    let supplied: Vec<_> = nodes
        .iter()
        .enumerate()
        .filter(|(_, node)| kind(**node) == NodeKind::Code)
        .map(|(at, node)| (at, *node))
        .collect();
    if supplied.len() < 2
        || !supplied.iter().any(|(_, node)| text(*node).is_empty())
        || nodes
            .iter()
            .any(|node| kind(*node) == NodeKind::Text && !text(*node).is_empty())
        || supplied.iter().any(|(_, node)| {
            ["lang", "dir", "data", "metadata"]
                .iter()
                .any(|field| node.get(field).is_some())
        })
    {
        return;
    }
    let actual: Vec<_> = pointer(read, base)
        .and_then(V::as_array)
        .map(|items| {
            items
                .iter()
                .filter(|node| kind(*node) == NodeKind::Code)
                .collect()
        })
        .unwrap_or_default();
    reconcile_segment(&supplied, &actual, base, added);
    for &(at, _) in &supplied {
        replaced.insert(format!("{base}/{at}"));
    }
    for (at, node) in nodes.iter().enumerate() {
        if kind(*node) == NodeKind::Text && text(*node).is_empty() {
            let path = format!("{base}/{at}");
            replaced.insert(path.clone());
            added.push(loss_entry(
                "structure-unspellable",
                "Carve source cannot spell a text node here".into(),
                path,
                None,
            ));
        }
    }
}

fn reconcile_segment(
    supplied: &[(usize, V<'_>)],
    actual: &[V<'_>],
    base: &str,
    added: &mut Vec<Entry>,
) {
    let mut cursor = 0;
    for node in actual {
        if cursor >= supplied.len() {
            break;
        }
        let exact = supplied
            .iter()
            .enumerate()
            .skip(cursor)
            .find(|(_, (_, candidate))| {
                text(*candidate) == text(*node) && attrs_equal(*candidate, *node)
            })
            .map(|(at, _)| at);
        let target = exact.unwrap_or(cursor);
        for &(at, _) in &supplied[cursor..target] {
            add_loss(base, at, None, added);
        }
        let (at, original) = supplied[target];
        if original.get("attrs").is_some()
            && (!attrs_equal(original, *node)
                || (text(original).is_empty()
                    && text(original) != text(*node)
                    && supplied[target + 1..]
                        .iter()
                        .any(|(_, later)| later.get("attrs").is_some())))
        {
            add_loss(base, at, Some("attrs"), added);
        }
        if text(original) != text(*node) {
            add_loss(base, at, Some("value"), added);
        }
        cursor = target + 1;
    }
    for &(at, _) in &supplied[cursor..] {
        add_loss(base, at, None, added);
    }
}

fn attrs_equal(first: V<'_>, second: V<'_>) -> bool {
    trees_equal(
        first.get("attrs").unwrap_or(V::Null),
        second.get("attrs").unwrap_or(V::Null),
    )
}

fn add_loss(base: &str, at: usize, field: Option<&str>, entries: &mut Vec<Entry>) {
    let path = format!("{base}/{at}");
    let (code, message, path) = match field {
        Some(field) => (
            "field-unspellable",
            format!("Carve source cannot spell field {field} of a code node here"),
            format!("{path}/{field}"),
        ),
        None => (
            "structure-unspellable",
            "Carve source cannot spell a code node here".to_string(),
            path,
        ),
    };
    entries.push(loss_entry(code, message, path, None));
}
