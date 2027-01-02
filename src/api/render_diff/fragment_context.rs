//! Definitions needed to render one diff fragment.

use super::{Value, children, kind};
use std::collections::{HashMap, HashSet};

pub(super) struct FragmentContext {
    base: Value,
    notes: HashMap<String, Value>,
}

impl FragmentContext {
    pub(super) fn new(mut base: Value) -> Self {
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
        Self { base, notes }
    }

    /// The document or include of this context with `node` and the definitions that it may read.
    pub(super) fn around(&self, node: Value) -> Value {
        let mut one = self.base.clone();
        if let Some(kept) = one
            .get_mut("children")
            .and_then(|value| value.as_array_mut())
        {
            if !self.notes.is_empty() {
                let mut names = NoteNames::default();
                names.collect(&node);
                let notes = names.names.iter().filter_map(|name| self.notes.get(*name));
                kept.extend(notes.cloned());
            }
            kept.insert(0, node);
        }
        one
    }
}

/// The fields of `doc` with `nodes` as its only blocks.
pub(super) fn document_of(doc: &Value, nodes: Vec<Value>) -> Value {
    let fields = doc.as_object().into_iter().flatten();
    let mut one: serde_json::Map<_, _> = fields
        .filter(|(key, _)| *key != "children")
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    one.insert("children".into(), nodes.into());
    one.into()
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

/// The fields and definitions that a single-block fragment keeps of a document or an include.
pub(super) fn fragment_base(doc: &Value) -> Value {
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
    document_of(doc, definitions)
}
