//! The whole-tree resolution each fragment of one side reads (C2-H-219, C2-H-096).

use super::{Carve, RenderOptions, Tree};
use crate::ast::owned::Node;
use crate::resolve::fragment::Facts;
use std::collections::HashSet;
use std::rc::Rc;

/// What a tree holds that reads other blocks: cross-references, numbered
/// captions or equations, and reference links that can only name a heading (C2-I-084).
#[derive(Default)]
struct Reads {
    xrefs: bool,
    numbered: bool,
    headings: bool,
    link_keys: Vec<String>,
}

impl Reads {
    fn of(children: &[Node]) -> Self {
        let mut reads = Self::default();
        for n in children {
            reads.walk(n, 1);
        }
        reads
    }

    fn walk(&mut self, n: &Node, depth: usize) {
        if depth > crate::resolve::WALK_CAP {
            return;
        }
        match n {
            Node::Xref(_) => self.xrefs = true,
            Node::Heading(_) => self.headings = true,
            Node::CaptionNumber(_) => self.numbered = true,
            Node::Math(m) if m.number_prefix.is_some() => self.numbered = true,
            Node::Link(l) => self
                .link_keys
                .extend(l.key.as_ref().map(ToString::to_string)),
            _ => {}
        }
        n.for_each_child(&mut |c| self.walk(c, depth + 1));
    }

    /// Whether a reference link names no definition, so it may fall back to a heading.
    fn other(&self, top: &[Node]) -> bool {
        if self.numbered {
            return true;
        }
        if !self.headings || self.link_keys.is_empty() {
            return false;
        }
        let defined: HashSet<&str> = top
            .iter()
            .filter_map(|n| match n {
                Node::LinkReferenceDefinition(d) => Some(d.key.as_str()),
                _ => None,
            })
            .collect();
        self.link_keys
            .iter()
            .any(|key| !defined.contains(key.as_str()))
    }
}

impl Carve {
    /// The facts of `tree` when one of its nodes reads them.
    pub(super) fn fragment_facts(&self, tree: &Tree, opts: &RenderOptions) -> Option<Rc<Facts>> {
        let top = &tree.document().children;
        let reads = Reads::of(top);
        let xrefs = reads.xrefs;
        if !xrefs && !reads.other(top) {
            return None;
        }
        let arena = crate::Arena::new();
        let mut doc = tree.document().in_arena(&arena);
        let facts = Facts::of(&doc, opts, &arena);
        if !xrefs {
            return Some(Rc::new(facts));
        }
        let quotes = opts
            .smart_typography
            .then_some(self.quote_glyphs.as_ref())
            .flatten();
        // C2-X-053: a cross-reference shows its target as the transforms leave it.
        let texts = if let Ok(Some(view)) = self.transformed_view(tree, opts) {
            let mut doc = view.document().in_arena(&arena);
            let _ = crate::resolve_tree(&mut doc, opts, &arena);
            crate::html::document_target_texts(&doc, opts, quotes)
        } else {
            let _ = crate::resolve_tree(&mut doc, opts, &arena);
            crate::html::document_target_texts(&doc, opts, quotes)
        };
        Some(Rc::new(facts.with_texts(texts)))
    }
}
