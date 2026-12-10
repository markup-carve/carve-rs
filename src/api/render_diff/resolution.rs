//! The whole-tree resolution each fragment of one side reads (C2-H-219, C2-H-096).

use super::{Carve, Error, Options, Tree, Value};
use crate::resolve::fragment::Facts;
use std::collections::HashSet;
use std::rc::Rc;

fn kind(node: &Value) -> Option<&str> {
    node.get("type").and_then(Value::as_str)
}

/// What a tree holds that reads other blocks: cross-references, numbered
/// captions or equations, and reference links that can only name a heading (C2-I-084).
struct Reads {
    xrefs: bool,
    other: bool,
}

fn reads(tree: &Value) -> Reads {
    let mut seen = Seen::default();
    seen.walk(tree, 0);
    let defined: HashSet<&str> = super::children(tree)
        .iter()
        .filter(|n| kind(n) == Some("link_reference_definition"))
        .filter_map(|n| n.get("key").and_then(Value::as_str))
        .collect();
    let other =
        seen.numbered || (seen.headings && seen.link_keys.iter().any(|key| !defined.contains(key)));
    Reads {
        xrefs: seen.xrefs,
        other,
    }
}

/// One walk over a tree, noting the nodes [`reads`] asks about.
#[derive(Default)]
struct Seen<'v> {
    xrefs: bool,
    numbered: bool,
    headings: bool,
    link_keys: Vec<&'v str>,
}

impl<'v> Seen<'v> {
    fn walk(&mut self, node: &'v Value, depth: usize) {
        if depth > crate::resolve::WALK_CAP {
            return;
        }
        match node {
            Value::Array(items) => items.iter().for_each(|item| self.walk(item, depth + 1)),
            Value::Object(map) => {
                self.note(node);
                map.iter()
                    .filter(|(key, _)| *key != "pos")
                    .for_each(|(_, value)| self.walk(value, depth + 1));
            }
            _ => {}
        }
    }

    fn note(&mut self, node: &'v Value) {
        match kind(node) {
            Some("xref") => self.xrefs = true,
            Some("heading") => self.headings = true,
            Some("caption_number") => self.numbered = true,
            Some("math") if node.get("numberPrefix").is_some() => self.numbered = true,
            Some("link") => {
                if let Some(key) = node.get("key").and_then(Value::as_str) {
                    self.link_keys.push(key);
                }
            }
            _ => {}
        }
    }
}

impl Carve {
    /// The facts of `tree` when one of its nodes reads them.
    pub(super) fn fragment_facts(
        &self,
        tree: &Value,
        opts: &Options,
    ) -> Result<Option<Rc<Facts>>, Error> {
        let reads = reads(tree);
        if !reads.xrefs && !reads.other {
            return Ok(None);
        }
        let tree = Tree::from_value(tree)?;
        let arena = crate::Arena::new();
        let mut doc = tree.document().in_arena(&arena);
        let facts = Facts::of(&doc, opts, &arena);
        if !reads.xrefs {
            return Ok(Some(Rc::new(facts)));
        }
        let _ = crate::resolve_tree(&mut doc, opts, &arena);
        let quotes = opts
            .smart_typography
            .then_some(self.quote_glyphs.as_ref())
            .flatten();
        let texts = crate::html::document_target_texts(&doc, opts, quotes);
        Ok(Some(Rc::new(facts.with_texts(texts))))
    }
}
