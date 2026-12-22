//! C2-X-032, C2-W-107: a claim can retain a reference in an inactive
//! source slot. Lint its resolved counterpart at the authored path.

use super::{HashMap, V, walk::Walk};
use crate::ast::{Document, Node};
use crate::resolve::walk::Slots;

#[derive(Default)]
struct References<'a> {
    by_span: HashMap<(u32, u32), &'a Node<'a>>,
}

impl<'a> References<'a> {
    fn record(&mut self, doc: &'a Document<'a>) {
        let mut walk = Slots::new(doc.children, ());
        while let Some((node, ())) = walk.next() {
            walk.descend(node, ());
            if reference(node)
                && let Some(pos) = node.pos()
            {
                self.by_span
                    .entry((pos.start_offset, pos.end_offset))
                    .or_insert(node);
            }
        }
    }

    fn resolve(&self, value: &mut V<'a>) {
        if let V::Node(node) = *value
            && reference(node)
            && let Some(pos) = node.pos()
            && let Some(&resolved) = self.by_span.get(&(pos.start_offset, pos.end_offset))
            && std::mem::discriminant(node) == std::mem::discriminant(resolved)
        {
            *value = V::Node(resolved);
        }
    }
}

fn reference(node: &Node<'_>) -> bool {
    matches!(
        node,
        Node::Link(_) | Node::Image(_) | Node::Xref(_) | Node::FootnoteRef(_)
    )
}

pub(super) fn walk<'a>(
    tree: Option<V<'a>>,
    original: Option<&'a Document<'a>>,
    arena: &'a crate::Arena,
    source: &str,
    extensions: &[crate::api::LintExtension],
) -> Walk<'a, 'a> {
    let Some(tree) = tree else {
        return Walk::empty();
    };
    let (V::Doc(selected), Some(original)) = (tree, original) else {
        return Walk::new(tree, arena, source);
    };
    let mut walk = Walk::claimed(tree, arena, source, original, extensions);
    // Pre-claim evidence fills gaps only when no active copy survives.
    let mut references = References::default();
    references.record(selected);
    references.record(original);
    for value in &mut walk.values {
        references.resolve(value);
    }
    for item in &mut walk.items {
        references.resolve(&mut item.node);
    }
    walk
}
