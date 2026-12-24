//! Attribute losses and missing boundaries in a supplied run of empty code.

use super::node::{for_each_slot, kind, pointer, span, text, trees_equal};
use super::{Entry, V, in_document_order, loss_entry};
use crate::api::ByteRange;
use crate::ast::NodeKind;
use crate::view::Arr;
use crate::write::grammar::ch;
use std::collections::HashSet;

/// `readback` gives the tree that `source` reads back as.
pub(super) fn reconcile<'r>(
    doc: V<'_>,
    source: &str,
    entries: Vec<Entry>,
    readback: &dyn Fn() -> Option<V<'r>>,
) -> Vec<Entry> {
    if !entries
        .iter()
        .any(|entry| entry.code == "structure-unspellable" || entry.code == "field-unspellable")
        || !source.contains("``")
    {
        return entries;
    }
    let Some(read) = readback() else {
        return entries;
    };
    let mut pending = vec![(doc, String::new())];
    let mut replaced = HashSet::new();
    let mut added = Vec::new();
    while let Some((parent, path)) = pending.pop() {
        for_each_slot(parent, false, &mut |slot, step, single| {
            let base = format!("{path}/{step}");
            if !single {
                reconcile_slot(doc, read, slot, &base, &mut replaced, &mut added);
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
    doc: V<'_>,
    read: V<'_>,
    slot: Arr<'_>,
    base: &str,
    replaced: &mut HashSet<String>,
    added: &mut Vec<Entry>,
) {
    let nodes: Vec<_> = slot.iter().collect();
    let segments = code_segments(&nodes, false, true);
    if !segments
        .iter()
        .any(|segment| segment.len() >= 2 && segment.iter().any(|(_, node)| text(*node).is_empty()))
        || segments.iter().flatten().any(|(_, node)| {
            ["lang", "dir", "data", "metadata"]
                .iter()
                .any(|field| node.get(field).is_some())
        })
    {
        return;
    }
    let stable = stable_readback_slot(doc, read, base);
    let read_slot = if stable {
        pointer(read, base).and_then(V::as_array)
    } else {
        unique_code_slot(read)
    };
    let Some(read_slot) = read_slot else {
        return;
    };
    let supplied: Vec<_> = segments.iter().flatten().copied().collect();
    if !stable && !related_code_slot(&supplied, read_slot) {
        return;
    }
    let actual_nodes: Vec<_> = read_slot.iter().collect();
    if !same_text_anchors(&nodes, &actual_nodes) {
        if reconcile_absorbed_text(&nodes, &actual_nodes, base, replaced, added) {
            return;
        }
        return;
    }
    reconcile_code_runs(&nodes, &actual_nodes, base, added);
    for &(at, _) in &supplied {
        replaced.insert(format!("{base}/{at}"));
    }
    for (at, node) in nodes.iter().enumerate() {
        if kind(*node) != NodeKind::Text {
            continue;
        }
        let path = format!("{base}/{at}");
        replaced.insert(path.clone());
        if text(*node).is_empty() {
            added.push(loss_entry(
                "structure-unspellable",
                "Carve source cannot spell a text node here".into(),
                path,
                node_range(*node),
            ));
        }
    }
}

fn related_code_slot(supplied: &[(usize, V<'_>)], actual: Arr<'_>) -> bool {
    actual
        .iter()
        .filter(|node| kind(*node) == NodeKind::Code)
        .any(|node| {
            supplied.iter().any(|(_, original)| {
                let value = text(*original);
                (!value.is_empty() && value == text(node))
                    || (original.get("attrs").is_some() && text(node).contains(ch::LBRACE))
            })
        })
}

fn code_segments<'a>(
    nodes: &[V<'a>],
    hard_breaks: bool,
    text_anchors: bool,
) -> Vec<Vec<(usize, V<'a>)>> {
    let mut segments = vec![Vec::new()];
    for (at, node) in nodes.iter().enumerate() {
        if hard_breaks && kind(*node) == NodeKind::HardBreak
            || text_anchors && kind(*node) == NodeKind::Text && !text(*node).is_empty()
        {
            segments.push(Vec::new());
        } else if kind(*node) == NodeKind::Code
            && let Some(current) = segments.last_mut()
        {
            current.push((at, *node));
        }
    }
    segments
}

fn same_text_anchors(original: &[V<'_>], actual: &[V<'_>]) -> bool {
    let values = |nodes: &[V<'_>]| {
        nodes
            .iter()
            .filter(|node| kind(**node) == NodeKind::Text && !text(**node).is_empty())
            .map(|node| text(*node).to_string())
            .collect::<Vec<_>>()
    };
    let expected = values(original);
    expected.is_empty() || expected == values(actual)
}

fn reconcile_absorbed_text(
    original: &[V<'_>],
    actual: &[V<'_>],
    base: &str,
    replaced: &mut HashSet<String>,
    added: &mut Vec<Entry>,
) -> bool {
    let codes: Vec<_> = original
        .iter()
        .enumerate()
        .filter(|(_, node)| kind(**node) == NodeKind::Code)
        .collect();
    let texts: Vec<_> = original
        .iter()
        .enumerate()
        .filter(|(_, node)| kind(**node) == NodeKind::Text)
        .collect();
    let read_codes: Vec<_> = actual
        .iter()
        .filter(|node| kind(**node) == NodeKind::Code)
        .collect();
    let [read_code] = read_codes.as_slice() else {
        return false;
    };
    if codes.len() < 2
        || texts.is_empty()
        || original
            .iter()
            .any(|node| !matches!(kind(*node), NodeKind::Code | NodeKind::Text))
        || codes.iter().any(|(_, node)| !text(**node).is_empty())
        || read_code.get("attrs").is_some()
        || text(**read_code)
            != texts
                .iter()
                .map(|(_, node)| text(**node))
                .collect::<String>()
    {
        return false;
    }
    for (index, (at, node)) in codes.iter().enumerate() {
        replaced.insert(format!("{base}/{at}"));
        if index == 0 {
            add_loss(base, *at, **node, Some("value"), added);
            if node.get("attrs").is_some() {
                add_loss(base, *at, **node, Some("attrs"), added);
            }
        } else {
            add_loss(base, *at, **node, None, added);
        }
    }
    for (at, node) in texts {
        let path = format!("{base}/{at}");
        replaced.insert(path.clone());
        added.push(loss_entry(
            "structure-unspellable",
            "Carve source cannot spell a text node here".into(),
            path,
            node_range(*node),
        ));
    }
    true
}

fn reconcile_code_runs(original: &[V<'_>], actual: &[V<'_>], base: &str, added: &mut Vec<Entry>) {
    let breaks = |nodes: &[V<'_>]| {
        nodes
            .iter()
            .filter(|node| kind(**node) == NodeKind::HardBreak)
            .count()
    };
    let split_breaks = breaks(original) > 0 && breaks(original) == breaks(actual);
    let supplied = code_segments(original, split_breaks, true);
    if let [segment] = supplied.as_slice() {
        let read: Vec<_> = actual
            .iter()
            .filter(|node| kind(**node) == NodeKind::Code)
            .copied()
            .collect();
        reconcile_segment(segment, &read, base, added, split_breaks);
        return;
    }
    let has_text = original
        .iter()
        .any(|node| kind(*node) == NodeKind::Text && !text(*node).is_empty());
    for (original, read) in supplied
        .iter()
        .zip(code_segments(actual, split_breaks, has_text))
    {
        let codes: Vec<_> = read.into_iter().map(|(_, node)| node).collect();
        reconcile_segment(original, &codes, base, added, split_breaks);
    }
}

fn unique_code_slot(read: V<'_>) -> Option<Arr<'_>> {
    let mut pending = vec![read];
    let mut found = None;
    while let Some(node) = pending.pop() {
        let mut duplicate = false;
        for_each_slot(node, false, &mut |slot, _, single| {
            if !single && slot.iter().any(|child| kind(child) == NodeKind::Code) {
                if found.is_some() {
                    duplicate = true;
                } else {
                    found = Some(slot);
                }
            }
            pending.extend(slot.iter());
        });
        if duplicate {
            return None;
        }
    }
    found
}

fn stable_readback_slot(doc: V<'_>, read: V<'_>, base: &str) -> bool {
    let mut path = String::new();
    for step in base.trim_start_matches('/').split('/') {
        if let Ok(at) = step.parse::<usize>() {
            let original = pointer(doc, &path).and_then(V::as_array);
            let actual = pointer(read, &path).and_then(V::as_array);
            if original.map(Arr::len) != actual.map(Arr::len) {
                return false;
            }
            path.push('/');
            path.push_str(step);
            if pointer(doc, &path).map(kind) != pointer(read, &path).map(kind)
                || at >= original.map_or(0, Arr::len)
            {
                return false;
            }
        } else {
            path.push('/');
            path.push_str(step);
        }
    }
    pointer(read, base).and_then(V::as_array).is_some()
}

fn reconcile_segment(
    supplied: &[(usize, V<'_>)],
    actual: &[V<'_>],
    base: &str,
    added: &mut Vec<Entry>,
    report_gained_attrs: bool,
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
        // A written attribute suffix can become the parsed value of an earlier
        // empty code node. In that case an equal literal value on a later node
        // is not evidence that the earlier node disappeared.
        let suffix_owner = exact.and_then(|end| {
            supplied
                .iter()
                .enumerate()
                .skip(cursor)
                .take(end - cursor)
                .find(|(_, (_, candidate))| {
                    text(*candidate).is_empty()
                        && candidate.get("attrs").is_some()
                        && text(*node).starts_with(ch::LBRACE)
                })
                .map(|(at, _)| at)
        });
        let target = suffix_owner.or(exact).unwrap_or(cursor);
        for &(at, original) in supplied.iter().skip(cursor).take(target - cursor) {
            add_loss(base, at, original, None, added);
        }
        report_matched_code_fields(supplied, target, *node, base, added, report_gained_attrs);
        cursor = target + 1;
    }
    for &(at, original) in supplied.iter().skip(cursor) {
        add_loss(base, at, original, None, added);
    }
}

fn report_matched_code_fields(
    supplied: &[(usize, V<'_>)],
    target: usize,
    actual: V<'_>,
    base: &str,
    added: &mut Vec<Entry>,
    report_gained_attrs: bool,
) {
    let Some(&(at, original)) = supplied.get(target) else {
        return;
    };
    if report_gained_attrs && original.get("attrs").is_none() && actual.get("attrs").is_some() {
        add_loss(base, at, original, None, added);
    }
    let later_attrs = supplied
        .iter()
        .skip(target + 1)
        .any(|(_, later)| later.get("attrs").is_some());
    if original.get("attrs").is_some()
        && (!attrs_equal(original, actual)
            || text(original).is_empty() && text(original) != text(actual) && later_attrs)
    {
        add_loss(base, at, original, Some("attrs"), added);
    }
    if text(original) != text(actual) {
        add_loss(base, at, original, Some("value"), added);
    }
}

fn attrs_equal(first: V<'_>, second: V<'_>) -> bool {
    trees_equal(
        first.get("attrs").unwrap_or(V::Null),
        second.get("attrs").unwrap_or(V::Null),
    )
}

fn node_range(node: V<'_>) -> Option<ByteRange> {
    span(node).map(|(start_offset, end_offset)| ByteRange {
        start_offset,
        end_offset,
    })
}

fn add_loss(base: &str, at: usize, node: V<'_>, field: Option<&str>, entries: &mut Vec<Entry>) {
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
    entries.push(loss_entry(code, message, path, node_range(node)));
}
