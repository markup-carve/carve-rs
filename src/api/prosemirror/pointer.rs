//! Restore editor pointers on typed callback children.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::Serialize;
use serde_json::{Map, Value};

use super::node::AST_CHILD_FIELDS;

type Node = Map<String, Value>;
type Items = [Value];

#[derive(Default)]
pub(super) struct PointerOrigins {
    returned: Vec<(Node, Node, bool)>,
    exact: BTreeMap<String, VecDeque<usize>>,
    unique: BTreeMap<String, usize>,
}

impl PointerOrigins {
    pub(super) fn remember(&mut self, clean: Node, raw: Node) {
        self.returned.push((clean, raw, false));
    }

    pub(super) fn restore(&mut self, node: &mut Node) {
        let ambiguous = self.ambiguous_types(node);
        self.index_exact(&ambiguous);
        self.restore_exact(node);
        let remaining = self.remaining_types();
        let mut candidates = BTreeMap::new();
        ast_children(node, &mut |child| {
            count_unmatched(child, &remaining, &mut candidates);
        });
        self.index_unique(&remaining);
        ast_children_mut(node, &mut |child| {
            self.restore_ordered(child, &candidates);
        });
    }

    fn index_exact(&mut self, ambiguous: &BTreeSet<String>) {
        self.exact.clear();
        for (index, (clean, _, _)) in self.returned.iter().enumerate() {
            if clean
                .get("type")
                .and_then(|value| value.as_str())
                .is_some_and(|kind| ambiguous.contains(kind))
            {
                continue;
            }
            if let Some(key) = json_key(clean) {
                self.exact.entry(key).or_default().push_back(index);
            }
        }
    }

    fn ambiguous_types(&self, node: &Node) -> BTreeSet<String> {
        let mut expected = BTreeMap::new();
        let mut kinds = BTreeMap::new();
        let mut ambiguous = BTreeSet::new();
        for (clean, _, _) in &self.returned {
            let Some(name) = clean.get("type").and_then(|value| value.as_str()) else {
                continue;
            };
            let Some(key) = json_key(clean) else {
                ambiguous.insert(name.to_string());
                continue;
            };
            *expected.entry(key.clone()).or_insert(0usize) += 1;
            kinds.insert(key, name.to_string());
        }
        let mut actual = BTreeMap::new();
        count_exact_keys(node, &expected, &mut actual);
        for (key, count) in expected {
            if (count > 1 || actual.get(&key) != Some(&count))
                && let Some(kind) = kinds.get(&key)
            {
                ambiguous.insert(kind.clone());
            }
        }
        ambiguous
    }

    fn restore_exact(&mut self, node: &mut Node) {
        if let Some(index) = json_key(node).and_then(|key| self.exact.get_mut(&key)?.pop_front())
            && let Some((clean, raw, used)) = self.returned.get_mut(index)
        {
            *used = true;
            overlay(node, clean, raw);
            return;
        }
        ast_children_mut(node, &mut |child| self.restore_exact(child));
    }

    fn remaining_types(&self) -> BTreeMap<String, usize> {
        let mut counts = BTreeMap::new();
        for (clean, _, used) in &self.returned {
            if !used && let Some(name) = clean.get("type").and_then(|value| value.as_str()) {
                *counts.entry(name.to_string()).or_default() += 1;
            }
        }
        counts
    }

    fn index_unique(&mut self, remaining: &BTreeMap<String, usize>) {
        self.unique.clear();
        for (index, (clean, _, used)) in self.returned.iter().enumerate() {
            if *used {
                continue;
            }
            if let Some(kind) = clean.get("type").and_then(|value| value.as_str())
                && remaining.get(kind) == Some(&1)
            {
                self.unique.insert(kind.to_string(), index);
            }
        }
    }

    fn restore_ordered(&mut self, node: &mut Node, candidates: &BTreeMap<String, usize>) {
        if node.contains_key("$pointer") {
            return;
        }
        if let Some(name) = node.get("type").and_then(|value| value.as_str())
            && candidates.get(name) == Some(&1)
            && let Some(index) = self.unique.remove(name)
            && let Some((clean, raw, used)) = self.returned.get_mut(index)
        {
            *used = true;
            overlay(node, clean, raw);
            return;
        }
        ast_children_mut(node, &mut |child| {
            self.restore_ordered(child, candidates);
        });
    }
}

fn count_unmatched(
    node: &Node,
    remaining: &BTreeMap<String, usize>,
    counts: &mut BTreeMap<String, usize>,
) {
    if node.contains_key("$pointer") {
        return;
    }
    if let Some(name) = node.get("type").and_then(|value| value.as_str())
        && remaining.contains_key(name)
    {
        *counts.entry(name.to_string()).or_default() += 1;
        return;
    }
    ast_children(node, &mut |child| count_unmatched(child, remaining, counts));
}

fn json_key(value: &impl Serialize) -> Option<String> {
    serde_json::to_string(value).ok()
}

fn count_exact_keys(
    node: &Node,
    expected: &BTreeMap<String, usize>,
    actual: &mut BTreeMap<String, usize>,
) {
    if let Some(key) = json_key(node)
        && expected.contains_key(&key)
    {
        *actual.entry(key).or_default() += 1;
    }
    ast_children(node, &mut |child| count_exact_keys(child, expected, actual));
}

fn ast_children(node: &Node, visit: &mut impl FnMut(&Node)) {
    for key in AST_CHILD_FIELDS {
        if let Some(value) = node.get(*key) {
            visit_ast_value(value, visit);
        }
    }
    if let Some(slots) = node.get("slots").and_then(|value| value.as_object()) {
        for value in slots.values() {
            visit_ast_value(value, visit);
        }
    }
    if let Some(value) = node
        .get("locator")
        .and_then(|value| value.as_object())
        .and_then(|locator| locator.get("children"))
    {
        visit_ast_value(value, visit);
    }
}

fn visit_ast_value(value: &Value, visit: &mut impl FnMut(&Node)) {
    if let Some(child) = value.as_object() {
        visit(child);
    } else if let Some(children) = value.as_array() {
        for child in children {
            if let Some(child) = child.as_object() {
                visit(child);
            }
        }
    }
}

fn ast_children_mut(node: &mut Node, visit: &mut impl FnMut(&mut Node)) {
    for key in AST_CHILD_FIELDS {
        if let Some(value) = node.get_mut(*key) {
            visit_ast_value_mut(value, visit);
        }
    }
    if let Some(slots) = node
        .get_mut("slots")
        .and_then(|value| value.as_object_mut())
    {
        for value in slots.values_mut() {
            visit_ast_value_mut(value, visit);
        }
    }
    if let Some(value) = node
        .get_mut("locator")
        .and_then(|value| value.as_object_mut())
        .and_then(|locator| locator.get_mut("children"))
    {
        visit_ast_value_mut(value, visit);
    }
}

pub(super) fn ast_children_with_paths_mut(
    node: &mut Node,
    path: &str,
    visit: &mut impl FnMut(&mut Value, String),
) {
    for key in AST_CHILD_FIELDS {
        if let Some(value) = node.get_mut(*key) {
            visit(value, format!("{path}/{key}"));
        }
    }
    if let Some(slots) = node.get_mut("slots").and_then(Value::as_object_mut) {
        for (name, value) in slots {
            visit(value, format!("{path}/slots/{name}"));
        }
    }
    if let Some(children) = node
        .get_mut("locator")
        .and_then(Value::as_object_mut)
        .and_then(|locator| locator.get_mut("children"))
    {
        visit(children, format!("{path}/locator/children"));
    }
}

fn visit_ast_value_mut(value: &mut Value, visit: &mut impl FnMut(&mut Node)) {
    if let Some(child) = value.as_object_mut() {
        visit(child);
    } else if let Some(children) = value.as_array_mut() {
        for child in children {
            if let Some(child) = child.as_object_mut() {
                visit(child);
            }
        }
    }
}

fn overlay(node: &mut Node, clean: &Node, raw: &Node) {
    overlay_scoped(node, clean, raw, false);
}

fn overlay_scoped(node: &mut Node, clean: &Node, raw: &Node, wrapper: bool) {
    if let Some(pointer) = raw.get("$pointer") {
        node.insert("$pointer".into(), pointer.clone());
    }
    for (key, value) in node {
        if !wrapper
            && !AST_CHILD_FIELDS.contains(&key.as_str())
            && key != "slots"
            && key != "locator"
        {
            continue;
        }
        let (Some(original), Some(origin)) = (clean.get(key), raw.get(key)) else {
            continue;
        };
        if let (Some(child), Some(original), Some(origin)) = (
            value.as_object_mut(),
            original.as_object(),
            origin.as_object(),
        ) {
            overlay_scoped(child, original, origin, key == "slots" || key == "locator");
        } else if let (Some(children), Some(originals), Some(origins)) =
            (value.as_array_mut(), original.as_array(), origin.as_array())
        {
            overlay_array(children, originals, origins);
        }
    }
}

fn overlay_array(children: &mut Items, clean: &Items, raw: &Items) {
    let pairs = pair_indices(children, clean);
    for (child, index) in children.iter_mut().zip(pairs) {
        let Some(index) = index else { continue };
        if let (Some(child), Some(original), Some(origin)) = (
            child.as_object_mut(),
            clean.get(index).and_then(|value| value.as_object()),
            raw.get(index).and_then(|value| value.as_object()),
        ) {
            overlay(child, original, origin);
        }
    }
}

fn pair_indices(children: &Items, clean: &Items) -> Vec<Option<usize>> {
    let mut used = vec![false; clean.len()];
    let mut pairs = vec![None; children.len()];
    let ambiguous = ambiguous_pair_kinds(children, clean);
    let mut originals: BTreeMap<String, VecDeque<usize>> = BTreeMap::new();
    for (index, original) in clean.iter().enumerate() {
        if let Some(key) = json_key(original) {
            originals.entry(key).or_default().push_back(index);
        }
    }
    for (child, pair) in children.iter().zip(&mut pairs) {
        if child
            .as_object()
            .and_then(|node| node.get("type"))
            .and_then(|value| value.as_str())
            .is_some_and(|kind| ambiguous.contains(kind))
        {
            continue;
        }
        if let Some(index) = json_key(child).and_then(|key| originals.get_mut(&key)?.pop_front())
            && let Some(flag) = used.get_mut(index)
        {
            *flag = true;
            *pair = Some(index);
        }
    }
    pair_changed(children, clean, &mut used, &mut pairs);
    pairs
}

fn ambiguous_pair_kinds(children: &Items, clean: &Items) -> BTreeSet<String> {
    let original_counts = value_counts_by_kind(clean);
    let current_counts = value_counts_by_kind(children);
    original_counts
        .into_iter()
        .filter(|(kind, counts)| {
            counts.values().any(|count| *count > 1)
                || (counts.values().sum::<usize>() > 1 && current_counts.get(kind) != Some(counts))
        })
        .map(|(kind, _)| kind)
        .collect()
}

fn value_counts_by_kind(items: &Items) -> BTreeMap<String, BTreeMap<String, usize>> {
    let mut counts = BTreeMap::new();
    for item in items {
        let Some(kind) = item
            .as_object()
            .and_then(|node| node.get("type"))
            .and_then(|value| value.as_str())
        else {
            continue;
        };
        if let Some(key) = json_key(item) {
            *counts
                .entry(kind.to_string())
                .or_insert_with(BTreeMap::new)
                .entry(key)
                .or_insert(0usize) += 1;
        }
    }
    counts
}

fn pair_changed(children: &Items, clean: &Items, used: &mut [bool], pairs: &mut [Option<usize>]) {
    let mut originals: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    let mut candidates = BTreeMap::new();
    for (index, original) in clean.iter().enumerate() {
        if used.get(index) == Some(&false)
            && let Some(name) = original
                .as_object()
                .and_then(|node| node.get("type"))
                .and_then(|value| value.as_str())
        {
            originals.entry(name).or_default().push(index);
        }
    }
    for (child, pair) in children.iter().zip(pairs.iter()) {
        if pair.is_none()
            && let Some(name) = child
                .as_object()
                .and_then(|node| node.get("type"))
                .and_then(|value| value.as_str())
        {
            *candidates.entry(name).or_insert(0usize) += 1;
        }
    }
    for (child, pair) in children.iter().zip(pairs.iter_mut()) {
        if pair.is_some() {
            continue;
        }
        let Some(name) = child
            .as_object()
            .and_then(|node| node.get("type"))
            .and_then(|value| value.as_str())
        else {
            continue;
        };
        if candidates.get(name) != Some(&1) {
            continue;
        }
        let Some(indices) = originals.get(name) else {
            continue;
        };
        if indices.len() != 1 {
            continue;
        }
        if let Some(index) = indices.first().copied()
            && let Some(flag) = used.get_mut(index)
        {
            *flag = true;
            *pair = Some(index);
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::{Node, PointerOrigins, overlay};

    fn object(value: Value) -> Node {
        match value {
            Value::Object(node) => node,
            _ => Node::new(),
        }
    }

    #[test]
    fn edited_sibling_matching_another_origin_has_no_child_pointer() {
        let first =
            object(json!({"type":"paragraph","children":[{"type":"text","value":"first"}]}));
        let second =
            object(json!({"type":"paragraph","children":[{"type":"text","value":"second"}]}));
        let mut origins = PointerOrigins::default();
        origins.remember(first, object(json!({"type":"paragraph","$pointer":"/content/0","children":[{"type":"text","value":"first"}]})));
        origins.remember(second.clone(), object(json!({"type":"paragraph","$pointer":"/content/1","children":[{"type":"text","value":"second"}]})));
        let mut out = object(json!({"type":"div","children":[second]}));
        origins.restore(&mut out);
        assert!(Value::Object(out).pointer("/children/0/$pointer").is_none());
    }

    #[test]
    fn identical_reordered_siblings_have_no_child_origin() {
        let child = json!({"type":"paragraph","children":[{"type":"text","value":"same"}]});
        let mut origins = PointerOrigins::default();
        for index in 0..2 {
            let mut raw = object(child.clone());
            raw.insert("$pointer".into(), json!(format!("/content/{index}")));
            origins.remember(object(child.clone()), raw);
        }
        let mut out = object(json!({"type":"div","children":[child.clone(),child]}));
        origins.restore(&mut out);
        let out = Value::Object(out);
        assert!(out.pointer("/children/0/$pointer").is_none());
        assert!(out.pointer("/children/1/$pointer").is_none());
    }

    #[test]
    fn matching_extension_payload_does_not_receive_origin_pointer() {
        let clean = json!({"type":"paragraph","children":[{"type":"text","value":"x"}]});
        let mut origins = PointerOrigins::default();
        origins.remember(
            object(clean.clone()),
            object(json!({
                "type":"paragraph","$pointer":"/content/0",
                "children":[{"type":"text","value":"x","$pointer":"/content/0/content/0"}]
            })),
        );
        let mut out = object(
            json!({"type":"block_extension","children":[],"payload":[{"format":"application/json","value":clean}]}),
        );
        origins.restore(&mut out);
        assert!(
            Value::Object(out)
                .pointer("/payload/0/value/$pointer")
                .is_none()
        );
    }

    #[test]
    fn singular_caption_child_keeps_its_editor_pointer() {
        let clean = json!({"type":"paragraph","children":[{"type":"text","value":"caption"}]});
        let mut origins = PointerOrigins::default();
        origins.remember(object(clean.clone()), object(json!({
            "type":"paragraph","$pointer":"/content/0","children":[{"type":"text","value":"caption"}]
        })));
        let mut out = object(json!({"type":"figure_group","caption":clean}));
        origins.restore(&mut out);
        assert_eq!(
            Value::Object(out).pointer("/caption/$pointer"),
            Some(&json!("/content/0"))
        );
    }

    #[test]
    fn nested_edited_sibling_matching_another_origin_has_no_child_pointer() {
        let clean = object(json!({"type":"block_quote","children":[
            {"type":"paragraph","children":[{"type":"text","value":"first"}]},
            {"type":"paragraph","children":[{"type":"text","value":"second"}]}
        ]}));
        let raw = object(
            json!({"type":"block_quote","$pointer":"/content/0","children":[
                {"type":"paragraph","$pointer":"/content/0/content/0","children":[{"type":"text","value":"first"}]},
                {"type":"paragraph","$pointer":"/content/0/content/1","children":[{"type":"text","value":"second"}]}
            ]}),
        );
        let mut changed = object(json!({"type":"block_quote","children":[
            {"type":"paragraph","children":[{"type":"text","value":"second"}]}
        ]}));
        overlay(&mut changed, &clean, &raw);
        let changed = Value::Object(changed);
        assert_eq!(changed.pointer("/$pointer"), Some(&json!("/content/0")));
        assert!(changed.pointer("/children/0/$pointer").is_none());
    }

    #[test]
    fn nested_identical_siblings_have_no_reordered_origin() {
        let child = json!({"type":"paragraph","children":[{"type":"text","value":"same"}]});
        let clean = object(json!({"type":"block_quote","children":[child.clone(),child.clone()]}));
        let raw = object(
            json!({"type":"block_quote","$pointer":"/content/0","children":[
                {"type":"paragraph","$pointer":"/content/0/content/0","children":[{"type":"text","value":"same"}]},
                {"type":"paragraph","$pointer":"/content/0/content/1","children":[{"type":"text","value":"same"}]}
            ]}),
        );
        let mut changed = object(json!({"type":"block_quote","children":[child.clone(),child]}));
        overlay(&mut changed, &clean, &raw);
        let changed = Value::Object(changed);
        assert!(changed.pointer("/children/0/$pointer").is_none());
        assert!(changed.pointer("/children/1/$pointer").is_none());
    }

    #[test]
    fn overlay_does_not_restore_pointer_named_extension_data() {
        let clean = json!({
            "type":"block_extension", "payload":[{"value":{"$pointer":"old"}}],
            "children":[{"type":"text","text":"body"}]
        })
        .as_object()
        .cloned()
        .unwrap_or_default();
        let raw = json!({
            "type":"block_extension", "$pointer":"/content/0",
            "payload":[{"value":{"$pointer":"old"}}],
            "children":[{"type":"text","text":"body","$pointer":"/content/0/content/0"}]
        })
        .as_object()
        .cloned()
        .unwrap_or_default();
        let mut changed = json!({
            "type":"block_extension", "payload":[{"value":{"$pointer":"edited"}}],
            "children":[{"type":"text","text":"body"}]
        })
        .as_object()
        .cloned()
        .unwrap_or_default();
        overlay(&mut changed, &clean, &raw);
        let changed = Value::Object(changed);
        assert_eq!(
            changed.pointer("/payload/0/value/$pointer"),
            Some(&json!("edited"))
        );
        assert_eq!(
            changed.pointer("/children/0/$pointer"),
            Some(&json!("/content/0/content/0"))
        );
    }
}
