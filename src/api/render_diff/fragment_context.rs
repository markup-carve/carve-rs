//! Definitions needed to render one diff fragment.

use super::{Value, children, kind};
use std::collections::{HashMap, HashSet};

pub(super) struct FragmentContext {
    base: Value,
    notes: HashMap<String, Value>,
}

impl FragmentContext {
    pub(super) fn new(full: &Value) -> Self {
        let mut base = full.clone();
        let mut notes = HashMap::new();
        let kept = children(full)
            .iter()
            .filter_map(|definition| {
                if kind(definition) != "footnote" {
                    return Some(definition.clone());
                }
                if let Some(key) = definition.get("key").and_then(Value::as_str) {
                    notes
                        .entry(key.to_string())
                        .or_insert_with(|| definition.clone());
                }
                None
            })
            .collect();
        base["children"] = Value::Array(kept);
        Self { base, notes }
    }

    pub(super) fn for_node(&self, node: &Value) -> Value {
        let mut one = self.base.clone();
        if let Some(Value::Array(kept)) = one.get_mut("children") {
            kept.insert(0, node.clone());
            if !self.notes.is_empty() {
                let mut names = NoteNames::default();
                names.collect(node);
                for name in names.names {
                    if let Some(note) = self.notes.get(name) {
                        kept.push(note.clone());
                    }
                }
            }
        }
        one
    }
}

#[derive(Default)]
struct NoteNames<'a> {
    names: Vec<&'a str>,
    seen: HashSet<&'a str>,
}

impl<'a> NoteNames<'a> {
    fn collect(&mut self, node: &'a Value) {
        match node {
            Value::Array(items) => {
                for item in items {
                    self.collect(item);
                }
            }
            Value::Object(fields) => {
                if kind(node) == "footnote_ref"
                    && let Some(key) = node.get("key").and_then(Value::as_str)
                    && self.seen.insert(key)
                {
                    self.names.push(key);
                }
                for value in fields.values() {
                    self.collect(value);
                }
            }
            _ => {}
        }
    }
}
