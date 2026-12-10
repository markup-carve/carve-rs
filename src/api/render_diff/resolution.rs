//! The whole-tree resolution each fragment of one side reads (C2-H-219, C2-H-096).

use super::{Carve, Options, Tree};
use crate::ast::Node;
use crate::resolve::fragment::Facts;
use std::collections::HashSet;
use std::rc::Rc;

/// What a tree holds that reads other blocks: cross-references, numbered
/// captions or equations, and reference links that can only name a heading (C2-I-084).
#[derive(Default)]
struct Reads<'r> {
    xrefs: bool,
    numbered: bool,
    headings: bool,
    link_keys: Vec<&'r str>,
}

impl<'r> Reads<'r> {
    fn of(children: &'r [Node<'_>]) -> Self {
        let mut reads = Self::default();
        reads.walk(children, 0);
        reads
    }

    fn walk(&mut self, nodes: &'r [Node<'_>], depth: usize) {
        if depth > crate::resolve::WALK_CAP {
            return;
        }
        for n in nodes {
            self.note(n);
            let columns: &[Node<'_>] = match n {
                Node::Table(t) => &*t.columns,
                _ => &[],
            };
            for c in crate::resolve::order::slots(n).chain(columns) {
                self.walk(std::slice::from_ref(c), depth + 1);
            }
        }
    }

    fn note(&mut self, n: &'r Node<'_>) {
        match n {
            Node::Xref(_) => self.xrefs = true,
            Node::Heading(_) => self.headings = true,
            Node::CaptionNumber(_) => self.numbered = true,
            Node::Math(m) if m.number_prefix.is_some() => self.numbered = true,
            Node::Link(l) => self.link_keys.extend(l.key),
            _ => {}
        }
    }

    /// Whether a reference link names no definition, so it may fall back to a heading.
    fn other(&self, top: &[Node<'_>]) -> bool {
        if self.numbered {
            return true;
        }
        if !self.headings || self.link_keys.is_empty() {
            return false;
        }
        let defined: HashSet<&str> = top
            .iter()
            .filter_map(|n| match n {
                Node::LinkReferenceDefinition(d) => Some(d.key),
                _ => None,
            })
            .collect();
        self.link_keys.iter().any(|key| !defined.contains(key))
    }
}

impl Carve {
    /// The facts of `tree` when one of its nodes reads them.
    pub(super) fn fragment_facts(&self, tree: &Tree, opts: &Options) -> Option<Rc<Facts>> {
        let arena = crate::Arena::new();
        let mut doc = tree.document().in_arena(&arena);
        let (xrefs, other) = {
            let reads = Reads::of(doc.children);
            (reads.xrefs, reads.other(doc.children))
        };
        if !xrefs && !other {
            return None;
        }
        let facts = Facts::of(&doc, opts, &arena);
        if !xrefs {
            return Some(Rc::new(facts));
        }
        let _ = crate::resolve_tree(&mut doc, opts, &arena);
        let quotes = opts
            .smart_typography
            .then_some(self.quote_glyphs.as_ref())
            .flatten();
        let texts = crate::html::document_target_texts(&doc, opts, quotes);
        Some(Rc::new(facts.with_texts(texts)))
    }
}
