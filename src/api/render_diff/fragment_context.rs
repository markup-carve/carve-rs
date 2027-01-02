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
        self.holding(&Names::default(), vec![node])
    }

    /// The document or include of this context with `inside`, and with the definitions that this or a node elsewhere
    /// with `names` may read.
    pub(super) fn holding(&self, names: &Names<'_>, inside: Vec<Value>) -> Value {
        let mut read = Vec::new();
        if !self.named.is_empty() {
            let mut own = Names::default();
            for node in &inside {
                own.collect(node);
            }
            read.extend(self.read([names, &own], true));
            for &note in &read {
                own.collect(note);
            }
            read.extend(self.read([names, &own], false));
        }
        let mut one = self.base.clone();
        if let Some(kept) = one.get_mut("children").and_then(|kept| kept.as_array_mut()) {
            kept.splice(0..0, inside);
            kept.extend(read.into_iter().cloned());
        }
        one
    }

    /// The definitions of `names`, each once: the notes, or the others. It takes no longer than this context has keys,
    /// as a block can name many files and many keys.
    fn read(&self, names: [&Names<'_>; 2], notes: bool) -> Vec<&Value> {
        let [first, second] = names.map(|names| if notes { &names.notes } else { &names.keys });
        let named: Vec<_> = if first.list.len() + second.list.len() <= self.named.len() {
            let more = second.list.iter().filter(|key| !first.seen.contains(*key));
            let keys = first.list.iter().chain(more);
            keys.filter_map(|key| self.named.get(*key)).collect()
        } else {
            let seen = |key: &str| first.seen.contains(key) || second.seen.contains(key);
            let mut own: Vec<_> = self.named.iter().filter(|(key, _)| seen(key)).collect();
            own.sort_by_key(|(key, _)| *key);
            own.into_iter().map(|(_, named)| named).collect()
        };
        let named = named.into_iter().flatten();
        named
            .filter(|definition| (kind(definition) == "footnote") == notes)
            .collect()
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
pub(super) struct Names<'a> {
    notes: Unique<'a>,
    keys: Unique<'a>,
}

impl<'a> Names<'a> {
    pub(super) fn collect<T: JsonTree>(&mut self, node: &'a T) {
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
