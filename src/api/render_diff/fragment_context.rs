//! Definitions needed to render one diff fragment.

use super::{Value, children, kind};
use crate::view::JsonTree;
use std::collections::{HashMap, HashSet};

pub(super) struct FragmentContext {
    /// The document or include with the definitions that every fragment gets.
    base: Value,
    /// The first definition of each kind by key. A fragment gets those it names, as all of them would cost their number per block.
    named: HashMap<String, Vec<Value>>,
}

impl FragmentContext {
    pub(super) fn new(mut base: Value) -> Self {
        let mut named: HashMap<_, Vec<_>> = HashMap::new();
        if let Some(kept) = base
            .get_mut("children")
            .and_then(|kept| kept.as_array_mut())
        {
            for definition in std::mem::take(kept) {
                let key = definition.get("key").and_then(|key| key.as_str());
                match key.filter(|_| kind(&definition) != "citation_definition") {
                    None => kept.push(definition),
                    Some(key) => {
                        let first = named.entry(key.to_string()).or_default();
                        if !first.iter().any(|one| kind(one) == kind(&definition)) {
                            first.push(definition);
                        }
                    }
                }
            }
        }
        Self { base, named }
    }

    /// The document or include of this context with `node` and the definitions that it may read.
    pub(super) fn around(&self, node: Value) -> Value {
        self.holding(None, Some(node))
    }

    /// The document or include of this context with `inside`, and with the definitions that this or `part`, which
    /// stands elsewhere, may read.
    pub(super) fn holding(&self, part: Option<&Value>, inside: Option<Value>) -> Value {
        let mut read = Vec::new();
        if !self.named.is_empty() {
            let mut names = Names::default();
            for reader in part.into_iter().chain(&inside) {
                names.collect(reader);
            }
            read.extend(self.read(&names, true));
            for &note in &read {
                names.collect(note);
            }
            read.extend(self.read(&names, false));
        }
        let mut one = self.base.clone();
        if let Some(kept) = one.get_mut("children").and_then(|kept| kept.as_array_mut()) {
            kept.splice(0..0, inside);
            kept.extend(read.into_iter().cloned());
        }
        one
    }

    /// The definitions of `names`: the notes, or the others.
    fn read(&self, names: &Names<'_>, notes: bool) -> impl Iterator<Item = &Value> {
        let names = if notes { &names.notes } else { &names.keys };
        let named = names.list.iter().filter_map(|key| self.named.get(*key));
        let named = named.flatten();
        named.filter(move |definition| (kind(definition) == "footnote") == notes)
    }
}

/// The fields of `node` with other blocks. Cloning the whole node per block would be quadratic.
pub(super) fn holding(node: &Value, blocks: Vec<Value>) -> Value {
    let fields = node.as_object().into_iter().flatten();
    let mut one: serde_json::Map<_, _> = fields
        .filter(|(key, _)| *key != "children")
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    one.insert("children".into(), blocks.into());
    one.into()
}

/// Each name once, in the order of its first use.
#[derive(Default)]
struct Unique<'a> {
    list: Vec<&'a str>,
    seen: HashSet<&'a str>,
}

impl<'a> Unique<'a> {
    fn add(&mut self, name: &'a str) {
        if self.seen.insert(name) {
            self.list.push(name);
        }
    }
}

/// The names that a node reads notes and other definitions by.
#[derive(Default)]
struct Names<'a> {
    notes: Unique<'a>,
    keys: Unique<'a>,
}

impl<'a> Names<'a> {
    fn collect<T: JsonTree>(&mut self, node: &'a T) {
        if let Some(items) = node.items() {
            for item in items {
                self.collect(item);
            }
        } else if let Some(fields) = node.entries() {
            if let Some(key) = node.field("key").and_then(T::string) {
                let names = match node.field("type").and_then(T::string) {
                    Some("footnote_ref") => &mut self.notes,
                    _ => &mut self.keys,
                };
                names.add(key);
            }
            fields.for_each(|(_, value)| self.collect(value));
        }
    }
}

/// Whether `node` defines what other blocks name.
pub(super) fn names_target<T: JsonTree>(node: &T) -> bool {
    matches!(
        node.field("type").and_then(T::string),
        Some("link_reference_definition" | "footnote" | "citation_definition" | "abbreviation_def")
    )
}

/// The fields and definitions that a single-block fragment keeps of a document or an include.
pub(super) fn fragment_base(doc: &Value) -> Value {
    let definitions: Vec<_> = children(doc)
        .iter()
        .filter(|node| names_target(*node))
        .cloned()
        .collect();
    holding(doc, definitions)
}
