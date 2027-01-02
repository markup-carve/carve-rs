//! The whole-tree resolution each fragment of one side reads (C2-H-219, C2-H-096).

use super::{Carve, RenderOptions, Tree};
use crate::ast::owned::Node;
use crate::ast::preorder::{self, View};
use crate::resolve::fragment::Facts;
use std::collections::HashSet;
use std::sync::Arc;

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
        preorder::visit(children, View::All, |n| {
            match n {
                Node::Xref(_) => reads.xrefs = true,
                Node::Heading(_) => reads.headings = true,
                Node::CaptionNumber(_) => reads.numbered = true,
                Node::Math(m) if m.number_prefix.is_some() => reads.numbered = true,
                Node::Link(l) => reads
                    .link_keys
                    .extend(l.key.as_ref().map(ToString::to_string)),
                _ => {}
            }
            true
        });
        reads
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
    pub(super) fn fragment_facts(&self, tree: &Tree, opts: &RenderOptions) -> Option<Arc<Facts>> {
        let top = &tree.document().children;
        let reads = Reads::of(top);
        let xrefs = reads.xrefs;
        if !xrefs && !reads.other(top) {
            return None;
        }
        // C2-X-032: the facts come from the view of each extension node that the render writes.
        let renderers = self.extensions.rendered_in(opts, self.standard);
        Some(Arc::new(crate::resolve::view::with_renderers(
            renderers,
            || {
                let _view = crate::resolve::view::scope();
                self.facts_in_view(tree, opts, xrefs)
            },
        )))
    }

    fn facts_in_view(&self, tree: &Tree, opts: &RenderOptions, xrefs: bool) -> Facts {
        let arena = crate::Arena::new();
        let mut doc = tree.document().in_arena(&arena);
        let facts = Facts::of(&doc, opts, &arena);
        if !xrefs {
            return facts;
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
        facts.with_texts(texts)
    }
}
