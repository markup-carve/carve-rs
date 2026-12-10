//! Restore editor pointers on typed callback children.

use std::collections::BTreeMap;

use serde_json::{Map, Value};

type Node = Map<String, Value>;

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
        if let Some((_, raw, used)) = self
            .returned
            .iter_mut()
            .find(|(clean, _, used)| !*used && node == clean)
        {
            *used = true;
            overlay(node, raw);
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
            if let Some((_, raw, used)) = self.returned.iter_mut().find(|(clean, _, used)| {
                !*used
                    && clean.get("type").and_then(|value| value.as_str()) == name
                    && name.is_some_and(|kind| remaining.get(kind) == candidates.get(kind))
            }) {
                *used = true;
                overlay(node, raw);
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

fn overlay(node: &mut Node, raw: &Node) {
    if let Some(pointer) = raw.get("$pointer") {
        node.insert("$pointer".into(), pointer.clone());
    }
    for (key, value) in node {
        let Some(origin) = raw.get(key) else { continue };
        if let (Some(child), Some(origin)) = (value.as_object_mut(), origin.as_object()) {
            overlay(child, origin);
        } else if let (Some(children), Some(origins)) = (value.as_array_mut(), origin.as_array()) {
            for (child, origin) in children.iter_mut().zip(origins) {
                if let (Some(child), Some(origin)) = (child.as_object_mut(), origin.as_object()) {
                    overlay(child, origin);
                }
            }
        }
    }
}
