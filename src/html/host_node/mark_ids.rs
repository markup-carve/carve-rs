//! The allocated note mark ids on the owned copy of a node.

use crate::ast::Node;
use crate::hash::AddrMap;

pub(super) fn copy(
    node: &Node<'_>,
    marks: &AddrMap<usize, String>,
    out: &mut crate::ast::owned::Node,
) {
    let mut ids = Vec::new();
    collect_mark_ids(node, marks, &mut ids);
    if ids.iter().any(Option::is_some) {
        stamp_mark_ids(out, &mut ids.into_iter());
    }
}

// Core rendering of a callback's owned slot makes another tree, so carry the
// parent's allocated mark ids on that copy before the callback receives it.
fn collect_mark_ids(
    node: &crate::ast::Node<'_>,
    marks: &crate::hash::AddrMap<usize, String>,
    ids: &mut Vec<Option<String>>,
) {
    if matches!(
        node,
        crate::ast::Node::FootnoteRef(_) | crate::ast::Node::InlineFootnote(_)
    ) {
        ids.push(marks.get(&crate::resolve::order::addr(node)).cloned());
    }
    node.for_each_child(&mut |child| collect_mark_ids(child, marks, ids));
    let slots = match node {
        crate::ast::Node::BlockExtension(x) => x.slots.as_deref(),
        crate::ast::Node::InlineExtension(x) => x.slots.as_deref(),
        _ => None,
    };
    for slot in slots.into_iter().flatten() {
        for child in slot.nodes.iter() {
            collect_mark_ids(child, marks, ids);
        }
    }
}

fn stamp_mark_ids(
    node: &mut crate::ast::owned::Node,
    ids: &mut impl Iterator<Item = Option<String>>,
) {
    match node {
        crate::ast::owned::Node::FootnoteRef(x) => {
            if let Some(id) = ids.next().flatten() {
                x.attrs.get_or_insert_with(Default::default).id = Some(id);
            }
        }
        crate::ast::owned::Node::InlineFootnote(x) => {
            if let Some(id) = ids.next().flatten() {
                x.attrs.get_or_insert_with(Default::default).id = Some(id);
            }
        }
        _ => {}
    }
    node.for_each_child_mut(&mut |child| stamp_mark_ids(child, ids));
    let slots = match node {
        crate::ast::owned::Node::BlockExtension(x) => x.slots.as_mut(),
        crate::ast::owned::Node::InlineExtension(x) => x.slots.as_mut(),
        _ => None,
    };
    for slot in slots.into_iter().flat_map(|slots| slots.0.iter_mut()) {
        for child in &mut slot.nodes {
            stamp_mark_ids(child, ids);
        }
    }
}
