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
    let defined: HashSet<&str> = super::children(tree)
        .iter()
        .filter(|n| kind(n) == Some("link_reference_definition"))
        .filter_map(|n| n.get("key").and_then(Value::as_str))
        .collect();
    let headings = super::profile::holds(tree, |n| kind(n) == Some("heading"), 0);
    let xrefs = super::profile::holds(tree, |n| kind(n) == Some("xref"), 0);
    let mut other = super::profile::holds(
        tree,
        |n| match kind(n) {
            Some("caption_number") => true,
            Some("math") => n.get("numberPrefix").is_some(),
            _ => false,
        },
        0,
    );
    if !other && headings {
        let mut links = Vec::new();
        keyed_links(tree, &mut links, 0);
        other = links.iter().any(|key| !defined.contains(key));
    }
    Reads { xrefs, other }
}

fn keyed_links<'v>(node: &'v Value, out: &mut Vec<&'v str>, depth: usize) {
    if depth > crate::resolve::WALK_CAP {
        return;
    }
    match node {
        Value::Array(items) => items
            .iter()
            .for_each(|item| keyed_links(item, out, depth + 1)),
        Value::Object(map) => {
            if kind(node) == Some("link")
                && let Some(key) = node.get("key").and_then(Value::as_str)
            {
                out.push(key);
            }
            map.iter()
                .filter(|(key, _)| *key != "pos")
                .for_each(|(_, value)| keyed_links(value, out, depth + 1));
        }
        _ => {}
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
