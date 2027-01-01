//! Definitions needed to render one diff fragment.

use super::copies::Includes;
use super::{Value, children, kind};
use std::collections::{HashMap, HashSet};

pub(super) struct FragmentContext {
    base: Value,
    notes: HashMap<String, Value>,
    includes: Includes,
}

impl FragmentContext {
    pub(super) fn new(mut base: Value, includes: Includes) -> Self {
        let mut notes = HashMap::new();
        if children(&base)
            .iter()
            .any(|definition| kind(definition) == "footnote")
            && let Some(kept) = base
                .get_mut("children")
                .and_then(|value| value.as_array_mut())
        {
            for definition in std::mem::take(kept) {
                if kind(&definition) != "footnote" {
                    kept.push(definition);
                } else if let Some(key) = definition.get("key").and_then(|value| value.as_str()) {
                    notes.entry(key.to_string()).or_insert(definition);
                }
            }
        }
        Self {
            base,
            notes,
            includes,
        }
    }

    pub(super) fn for_node(&self, node: &Value) -> Value {
        let mut one = self.base.clone();
        if let Some(kept) = one
            .get_mut("children")
            .and_then(|value| value.as_array_mut())
        {
            kept.insert(0, node.clone());
            kept.extend(self.includes.named_in(node).cloned());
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
        if let Some(items) = node.as_array() {
            for item in items {
                self.collect(item);
            }
        } else if let Some(fields) = node.as_object() {
            if kind(node) == "footnote_ref"
                && let Some(key) = node.get("key").and_then(|value| value.as_str())
                && self.seen.insert(key)
            {
                self.names.push(key);
            }
            for value in fields.values() {
                self.collect(value);
            }
        }
    }
}

/// The document fields and definitions a single-block fragment keeps.
pub(super) fn fragment_base(doc: &Value) -> Value {
    let mut base = serde_json::Map::new();
    if let Some(map) = doc.as_object() {
        for (key, value) in map {
            if key != "children" {
                base.insert(key.clone(), value.clone());
            }
        }
    }
    let definitions: Vec<_> = children(doc)
        .iter()
        .filter(|n| {
            matches!(
                kind(n),
                "link_reference_definition"
                    | "footnote"
                    | "citation_definition"
                    | "abbreviation_def"
            )
        })
        .cloned()
        .collect();
    base.insert("children".into(), definitions.into());
    base.into()
}
