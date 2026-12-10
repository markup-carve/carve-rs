//! Restore editor pointers on typed callback children.

use std::collections::BTreeMap;

use serde_json::{Map, Value};

use super::node::AST_CHILD_FIELDS;

type Node = Map<String, Value>;
type Items = [Value];

#[derive(Default)]
pub(super) struct PointerOrigins {
    returned: Vec<(Node, Node, bool)>,
}

impl PointerOrigins {
    pub(super) fn remember(&mut self, clean: Node, raw: Node) {
        self.returned.push((clean, raw, false));
    }

    pub(super) fn restore(&mut self, node: &mut Node) {
        self.restore_exact(node);
        let remaining = self.remaining_types();
        let mut candidates = BTreeMap::new();
        for value in node.values() {
            count_unmatched(value, &remaining, &mut candidates);
        }
        for value in node.values_mut() {
            self.restore_ordered(value, &remaining, &candidates);
        }
    }

    fn restore_exact(&mut self, node: &mut Node) {
        if let Some((clean, raw, used)) = self
            .returned
            .iter_mut()
            .find(|(clean, _, used)| !*used && node == clean)
        {
            *used = true;
            overlay(node, clean, raw);
            return;
        }
        for value in node.values_mut() {
            self.visit_exact(value);
        }
    }

    fn visit_exact(&mut self, value: &mut Value) {
        if let Some(node) = value.as_object_mut() {
            self.restore_exact(node);
        } else if let Some(children) = value.as_array_mut() {
            for child in children {
                self.visit_exact(child);
            }
        }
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

    fn restore_ordered(
        &mut self,
        value: &mut Value,
        remaining: &BTreeMap<String, usize>,
        candidates: &BTreeMap<String, usize>,
    ) {
        if let Some(node) = value.as_object_mut() {
            if node.contains_key("$pointer") {
                return;
            }
            let name = node.get("type").and_then(|value| value.as_str());
            if let Some((clean, raw, used)) = self.returned.iter_mut().find(|(clean, _, used)| {
                !*used
                    && clean.get("type").and_then(|value| value.as_str()) == name
                    && name.is_some_and(|kind| {
                        remaining.get(kind) == Some(&1) && candidates.get(kind) == Some(&1)
                    })
            }) {
                *used = true;
                overlay(node, clean, raw);
                return;
            }
            for child in node.values_mut() {
                self.restore_ordered(child, remaining, candidates);
            }
        } else if let Some(children) = value.as_array_mut() {
            for child in children {
                self.restore_ordered(child, remaining, candidates);
            }
        }
    }
}

fn count_unmatched(
    value: &Value,
    remaining: &BTreeMap<String, usize>,
    counts: &mut BTreeMap<String, usize>,
) {
    if let Some(node) = value.as_object() {
        if node.contains_key("$pointer") {
            return;
        }
        if let Some(name) = node.get("type").and_then(|value| value.as_str())
            && remaining.contains_key(name)
        {
            *counts.entry(name.to_string()).or_default() += 1;
            return;
        }
        for child in node.values() {
            count_unmatched(child, remaining, counts);
        }
    } else if let Some(children) = value.as_array() {
        for child in children {
            count_unmatched(child, remaining, counts);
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
    for (child, pair) in children.iter().zip(&mut pairs) {
        if let Some((index, _)) = clean
            .iter()
            .enumerate()
            .find(|(index, original)| used.get(*index) == Some(&false) && *original == child)
            && let Some(flag) = used.get_mut(index)
        {
            *flag = true;
            *pair = Some(index);
        }
    }
    pair_changed(children, clean, &mut used, &mut pairs);
    pairs
}

fn pair_changed(children: &Items, clean: &Items, used: &mut [bool], pairs: &mut [Option<usize>]) {
    let mut originals = BTreeMap::new();
    let mut candidates = BTreeMap::new();
    for (original, used) in clean.iter().zip(used.iter()) {
        if !*used
            && let Some(name) = original
                .as_object()
                .and_then(|node| node.get("type"))
                .and_then(|value| value.as_str())
        {
            *originals.entry(name).or_insert(0usize) += 1;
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
        let name = child
            .as_object()
            .and_then(|node| node.get("type"))
            .and_then(|value| value.as_str());
        if let Some((index, _)) = clean.iter().enumerate().find(|(index, original)| {
            used.get(*index) == Some(&false)
                && original
                    .as_object()
                    .and_then(|node| node.get("type"))
                    .and_then(|value| value.as_str())
                    == name
                && name.is_some_and(|kind| {
                    originals.get(kind) == Some(&1) && candidates.get(kind) == Some(&1)
                })
        }) && let Some(flag) = used.get_mut(index)
        {
            *flag = true;
            *pair = Some(index);
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::overlay;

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
