//! Host-supplied tree identities carried through an editor reparse (C2-A-227).

use super::incremental::TextChange;
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};

type SpanIndex = HashMap<(String, String, (usize, usize)), Vec<String>>;

fn nodes(tree: &Value) -> Vec<(String, &Value)> {
    let mut found = Vec::new();
    let mut pending = vec![(String::new(), tree)];
    while let Some((path, value)) = pending.pop() {
        if value["type"].is_string() {
            found.push((path.clone(), value));
        }
        if let Some(fields) = value.as_object() {
            for (key, child) in fields.iter().rev() {
                if matches!(key.as_str(), "data" | "props" | "pos" | "segments") {
                    continue;
                }
                pending.push((format!("{path}/{}", escape(key)), child));
            }
        } else if let Some(items) = value.as_array() {
            for (index, child) in items.iter().enumerate().rev() {
                pending.push((format!("{path}/{index}"), child));
            }
        }
    }
    found
}

fn escape(key: &str) -> String {
    key.replace('~', "~0").replace('/', "~1")
}

fn parent(path: &str, paths: &HashSet<String>) -> String {
    let mut at = path;
    while let Some(index) = at.rfind('/') {
        at = &at[..index];
        if paths.contains(at) {
            return at.to_string();
        }
    }
    String::new()
}

fn span(node: &Value) -> Option<(usize, usize)> {
    let pos = &node["pos"];
    Some((
        pos["startOffset"].as_u64()?.try_into().ok()?,
        pos["endOffset"].as_u64()?.try_into().ok()?,
    ))
}

fn shifted_span(span: (usize, usize), changes: &[TextChange]) -> Option<(usize, usize)> {
    let mut delta = 0isize;
    for change in changes {
        if change.range.start < span.1 && change.range.end > span.0
            || change.range.is_empty() && change.range.start > span.0 && change.range.start < span.1
        {
            return None;
        }
        if change.range.end <= span.0 {
            delta += isize::try_from(change.replacement.len()).ok()?
                - isize::try_from(change.range.len()).ok()?;
        }
    }
    Some((
        span.0.checked_add_signed(delta)?,
        span.1.checked_add_signed(delta)?,
    ))
}

fn same_bytes(old: &str, new: &str, before: (usize, usize), after: (usize, usize)) -> bool {
    old.get(before.0..before.1)
        .is_some_and(|text| new.get(after.0..after.1) == Some(text))
}

struct MatchContext<'a> {
    changes: &'a [TextChange],
    before: &'a str,
    after: &'a str,
    initial: bool,
    old_parent: &'a Value,
    new_parent: &'a Value,
    old_parent_path: &'a str,
    new_parent_path: &'a str,
    reserved: &'a HashMap<(String, String, (usize, usize)), String>,
    matched: &'a HashMap<String, String>,
}

fn match_node(
    old: &Value,
    old_path: &str,
    candidates: &[&(String, &Value)],
    context: &MatchContext<'_>,
) -> Option<String> {
    let kind = old["type"].as_str()?;
    let shifted = span(old).and_then(|range| shifted_span(range, context.changes));
    let exact: Vec<_> = candidates
        .iter()
        .filter(|(path, node)| {
            node["type"] == kind
                && (if context.initial {
                    path == old_path
                } else {
                    shifted.is_some_and(|target| {
                        span(node) == Some(target)
                            && span(old).is_some_and(|range| {
                                same_bytes(context.before, context.after, range, target)
                            })
                    })
                })
        })
        .collect();
    if exact.len() == 1 {
        return exact.first().map(|(path, _)| path.clone());
    }
    if context.initial {
        return None;
    }
    if span(old).is_none() {
        return match_unpositioned(old, old_path, candidates, context);
    }
    match_opening(old, old_path, candidates, context)
}

// A container can grow around a newly inserted child. Preserve its parent
// match only when its type and shifted opener identify one candidate.
fn match_opening(
    old: &Value,
    old_path: &str,
    candidates: &[&(String, &Value)],
    context: &MatchContext<'_>,
) -> Option<String> {
    old.get("children")?;
    let kind = old["type"].as_str()?;
    let (start, end) = span(old)?;
    if context.changes.iter().any(|change| {
        !change.range.is_empty() && change.range.start <= start && change.range.end >= end
    }) {
        return None;
    }
    let moved = shifted_span((start, start), context.changes)?.0;
    let opening: Vec<_> = candidates
        .iter()
        .filter(|(_, node)| {
            node["type"] == kind
                && span(node).is_some_and(|range| range.0 == moved || range.0 == start)
        })
        .collect();
    if opening.len() != 1 {
        return None;
    }
    let (path, node) = opening.first()?;
    let key = (
        context.old_parent_path.to_string(),
        kind.to_string(),
        span(node)?,
    );
    if context
        .reserved
        .get(&key)
        .is_some_and(|owner| owner != old_path)
    {
        return None;
    }
    Some((*path).clone())
}

fn exact_reservations(
    old_nodes: &[(String, &Value)],
    old_paths: &HashSet<String>,
    changes: &[TextChange],
    before: &str,
    after: &str,
) -> HashMap<(String, String, (usize, usize)), String> {
    let mut reserved = HashMap::new();
    for (path, node) in old_nodes {
        let Some(kind) = node["type"].as_str() else {
            continue;
        };
        let Some(span) = span(node) else { continue };
        let Some(target) = shifted_span(span, changes) else {
            continue;
        };
        if same_bytes(before, after, span, target) {
            reserved.insert(
                (parent(path, old_paths), kind.to_string(), target),
                path.clone(),
            );
        }
    }
    reserved
}

fn match_unpositioned(
    old: &Value,
    old_path: &str,
    candidates: &[&(String, &Value)],
    context: &MatchContext<'_>,
) -> Option<String> {
    let old_parent = context.old_parent;
    let new_parent = context.new_parent;
    let old_parent_path = context.old_parent_path;
    let new_parent_path = context.new_parent_path;
    let old_index: usize = old_path.rsplit('/').next()?.parse().ok()?;
    let slot = old_path.rsplit('/').nth(1)?;
    let old_list = old_parent[slot].as_array()?;
    let new_list = new_parent[slot].as_array()?;
    if old["type"] == "table_column"
        && let Some(path) = match_table_column(
            candidates,
            old_parent,
            new_parent,
            old_parent_path,
            new_parent_path,
            old_index,
            context.matched,
        )
    {
        return Some(path);
    }
    if old_list.len() != new_list.len() {
        return None;
    }
    let same_path = format!(
        "{new_parent_path}{}",
        old_path.strip_prefix(old_parent_path)?
    );
    candidates
        .iter()
        .find(|(path, node)| node["type"] == old["type"] && path == &same_path)
        .map(|(path, _)| path.clone())
}

fn match_table_column(
    candidates: &[&(String, &Value)],
    old_parent: &Value,
    new_parent: &Value,
    old_parent_path: &str,
    new_parent_path: &str,
    old_index: usize,
    matched: &HashMap<String, String>,
) -> Option<String> {
    if let Some(index) = matched_column_index(old_parent, old_parent_path, old_index, matched) {
        let next = format!("{new_parent_path}/columns/{index}");
        if candidates
            .iter()
            .any(|(path, node)| path == &next && node["type"] == "table_column")
        {
            return Some(next);
        }
    }
    let label = column_text(old_parent, old_index)?;
    let matches: Vec<_> = candidates
        .iter()
        .filter(|(path, node)| {
            node["type"] == "table_column"
                && path
                    .rsplit('/')
                    .next()
                    .and_then(|part| part.parse::<usize>().ok())
                    .and_then(|index| column_text(new_parent, index))
                    == Some(label.clone())
        })
        .collect();
    matches
        .first()
        .filter(|_| matches.len() == 1)
        .map(|(path, _)| path.clone())
}

fn matched_column_index(
    table: &Value,
    table_path: &str,
    old_index: usize,
    matched: &HashMap<String, String>,
) -> Option<usize> {
    for (group_index, group) in table["children"].as_array()?.iter().enumerate() {
        if !matches!(
            group["type"].as_str(),
            Some("table_head" | "table_body" | "table_foot")
        ) {
            continue;
        }
        for (row_index, _) in group["children"].as_array()?.iter().enumerate() {
            let old_cell = format!(
                "{table_path}/children/{group_index}/children/{row_index}/children/{old_index}"
            );
            if let Some(new_cell) = matched.get(&old_cell) {
                return new_cell.rsplit('/').next()?.parse().ok();
            }
        }
    }
    None
}

fn column_text(table: &Value, index: usize) -> Option<String> {
    let group = table["children"].as_array()?.iter().find(|node| {
        matches!(
            node["type"].as_str(),
            Some("table_head" | "table_body" | "table_foot")
        )
    })?;
    let row = group["children"]
        .as_array()?
        .iter()
        .find(|node| node["type"] == "table_row")?;
    let cell = row["children"].get(index)?;
    let mut text = String::new();
    let mut pending = vec![cell];
    while let Some(node) = pending.pop() {
        if let Some(value) = node["value"].as_str() {
            text.push_str(value);
        }
        if let Some(children) = node["children"].as_array() {
            pending.extend(children.iter().rev());
        }
    }
    (!text.is_empty()).then_some(text)
}

fn fast_match(
    old: &Value,
    old_path: &str,
    new_parent: &str,
    new: &Value,
    by_span: &SpanIndex,
    context: (&[TextChange], &str, &str, bool),
) -> Option<String> {
    let (changes, before, after, initial) = context;
    let kind = old["type"].as_str()?;
    if initial {
        return (new.pointer(old_path)?["type"] == kind).then(|| old_path.to_string());
    }
    let range = span(old)?;
    let shifted = shifted_span(range, changes)?;
    if !same_bytes(before, after, range, shifted) {
        return None;
    }
    let matches = by_span.get(&(new_parent.to_string(), kind.to_string(), shifted))?;
    matches.first().filter(|_| matches.len() == 1).cloned()
}

fn matched_paths(
    old: &Value,
    new: &Value,
    changes: &[TextChange],
    before: &str,
    after: &str,
    initial: bool,
) -> HashMap<String, String> {
    let old_nodes = nodes(old);
    let new_nodes = nodes(new);
    let old_paths: HashSet<_> = old_nodes.iter().map(|(path, _)| path.clone()).collect();
    let new_paths: HashSet<_> = new_nodes.iter().map(|(path, _)| path.clone()).collect();
    let mut by_parent: HashMap<String, Vec<usize>> = HashMap::new();
    let mut by_span = SpanIndex::new();
    for (index, (path, node)) in new_nodes.iter().enumerate() {
        by_parent
            .entry(parent(path, &new_paths))
            .or_default()
            .push(index);
        if let (Some(kind), Some(range)) = (node["type"].as_str(), span(node)) {
            by_span
                .entry((parent(path, &new_paths), kind.to_string(), range))
                .or_default()
                .push(path.clone());
        }
    }
    let reserved = exact_reservations(&old_nodes, &old_paths, changes, before, after);
    let mut matched = HashMap::from([(String::new(), String::new())]);
    let mut used = HashSet::from([String::new()]);
    for (old_path, old_node) in &old_nodes {
        if old_path.is_empty() {
            continue;
        }
        let old_parent = parent(old_path, &old_paths);
        let Some(new_parent) = matched.get(&old_parent) else {
            continue;
        };
        if let Some(path) = fast_match(
            old_node,
            old_path,
            new_parent,
            new,
            &by_span,
            (changes, before, after, initial),
        ) && !used.contains(&path)
        {
            used.insert(path.clone());
            matched.insert(old_path.clone(), path);
            continue;
        }
        let candidates: Vec<_> = by_parent
            .get(new_parent)
            .into_iter()
            .flatten()
            .filter_map(|&index| new_nodes.get(index))
            .filter(|(path, _)| !used.contains(path))
            .collect();
        let Some(old_parent_node) = old.pointer(&old_parent) else {
            continue;
        };
        let Some(new_parent_node) = new.pointer(new_parent) else {
            continue;
        };
        let context = MatchContext {
            changes,
            before,
            after,
            initial,
            old_parent: old_parent_node,
            new_parent: new_parent_node,
            old_parent_path: &old_parent,
            new_parent_path: new_parent,
            reserved: &reserved,
            matched: &matched,
        };
        if let Some(path) = match_node(old_node, old_path, &candidates, &context) {
            used.insert(path.clone());
            matched.insert(old_path.clone(), path);
        }
    }
    matched
}

fn host_ids(old: &Value, matched: HashMap<String, String>) -> Vec<(String, Value)> {
    let mut ids = Vec::new();
    for (old_path, new_path) in matched {
        let Some(identity) = old
            .pointer(&old_path)
            .and_then(|node| node.pointer("/data/carve.identity"))
        else {
            continue;
        };
        ids.push((new_path, identity.clone()));
    }
    ids
}

fn declare(new: &mut Value, declaration: &Value) {
    let Some(root) = new.as_object_mut() else {
        return;
    };
    let entries = root
        .entry("extensions")
        .or_insert_with(|| Value::Array(Vec::new()));
    let Some(entries) = entries.as_array_mut() else {
        return;
    };
    if !entries
        .iter()
        .any(|entry| entry["name"] == "carve.identity")
    {
        entries.push(declaration.clone());
    }
}

/// Copy only ids of uniquely matched nodes; unmatched nodes remain without a host id.
pub(crate) fn carry(
    old: &Value,
    new: &mut Value,
    changes: &[TextChange],
    before: &str,
    after: &str,
    initial: bool,
) {
    let Some(declaration) = old["extensions"].as_array().and_then(|entries| {
        entries
            .iter()
            .find(|entry| entry["name"] == "carve.identity" && entry["version"] == "1")
    }) else {
        return;
    };
    let ids = host_ids(
        old,
        matched_paths(old, new, changes, before, after, initial),
    );
    if ids.is_empty() {
        return;
    }
    declare(new, declaration);
    for (path, identity) in ids {
        if let Some(node) = new.pointer_mut(&path).and_then(Value::as_object_mut) {
            let data = node
                .entry("data")
                .or_insert_with(|| Value::Object(Map::default()));
            if let Some(fields) = data.as_object_mut() {
                fields.insert("carve.identity".to_string(), identity);
            }
        }
    }
}
