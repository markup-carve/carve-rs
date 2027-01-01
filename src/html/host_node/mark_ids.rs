//! The allocated note mark ids on the owned copy of a node.

use crate::ast::preorder::{self, View};
use crate::ast::{Node, owned};
use crate::hash::AddrMap;

pub(super) fn copy(
    node: &Node<'_>,
    marks: &AddrMap<usize, String>,
    out: &mut owned::Node,
) {
    let ids = collect_mark_ids(node, marks);
    if ids.iter().any(Option::is_some) {
        stamp_mark_ids(out, ids);
    }
}

// Core rendering of a callback's owned slot makes another tree, so carry the
// parent's allocated mark ids on that copy before the callback receives it.
fn collect_mark_ids(
    node: &Node<'_>,
    marks: &AddrMap<usize, String>,
) -> Vec<Option<String>> {
    let mut ids = Vec::new();
    preorder::visit(std::slice::from_ref(node), View::All, |node| {
        if matches!(node, Node::FootnoteRef(_) | Node::InlineFootnote(_)) {
            ids.push(marks.get(&crate::resolve::order::addr(node)).cloned());
        }
        true
    });
    ids
}

fn stamp_mark_ids(node: &mut owned::Node, ids: Vec<Option<String>>) {
    let mut ids = ids.into_iter();
    preorder::visit_mut(std::slice::from_mut(node), View::All, |node| {
        let attrs = match node {
            owned::Node::FootnoteRef(x) => &mut x.attrs,
            owned::Node::InlineFootnote(x) => &mut x.attrs,
            _ => return true,
        };
        if let Some(id) = ids.next().flatten() {
            attrs.get_or_insert_with(Default::default).id = Some(id);
        }
        true
    });
}
