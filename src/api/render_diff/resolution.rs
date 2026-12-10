//! The whole-tree resolution each fragment of one side reads (C2-H-219, C2-H-096).

use super::{Carve, Error, Options, Tree, Value};
use crate::resolve::fragment::Facts;
use std::rc::Rc;

/// A node whose resolution reads other blocks: a cross-reference, a numbered
/// caption or equation, or a reference link that can name a heading (C2-I-084).
fn reads_document(node: &Value) -> bool {
    match node.get("type").and_then(Value::as_str) {
        Some("xref" | "caption_number") => true,
        Some("math") => node.get("numberPrefix").is_some(),
        Some("link") => node.get("key").is_some(),
        _ => false,
    }
}

impl Carve {
    /// The facts of `tree` when one of its nodes reads them.
    pub(super) fn fragment_facts(
        &self,
        tree: &Value,
        opts: &Options,
    ) -> Result<Option<Rc<Facts>>, Error> {
        if !super::profile::holds(tree, reads_document, 0) {
            return Ok(None);
        }
        let tree = Tree::from_value(tree)?;
        let arena = crate::Arena::new();
        let mut doc = tree.document().in_arena(&arena);
        let facts = Facts::of(&doc, opts, &arena);
        let _ = crate::resolve_tree(&mut doc, opts, &arena);
        let quotes = opts
            .smart_typography
            .then_some(self.quote_glyphs.as_ref())
            .flatten();
        let texts = crate::html::document_target_texts(&doc, opts, quotes);
        Ok(Some(Rc::new(facts.with_texts(texts))))
    }
}
