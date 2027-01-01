//! Stable identities for copies of positionless diff fragments.

use super::Tree;
use crate::ast::owned::{Node, Pos};
use crate::ast::preorder::{self, View};

/// A copied positionless tree needs an occurrence identity that survives a fragment copy.
pub(super) fn stable_fragment_positions(mut tree: Tree) -> (Tree, bool) {
    let children = &tree.document().children;
    if !preorder::any(children, View::All, is_numbered)
        || !preorder::any(children, View::All, |node| node.pos().is_none())
    {
        return (tree, false);
    }
    tree.document.with_mut(|document| {
        let mut next = highest_offset(&document.children);
        preorder::visit_mut(&mut document.children, View::All, |node| {
            assign_missing_position(node, &mut next);
            true
        });
    });
    tree.json = std::sync::OnceLock::new();
    (tree, true)
}

fn is_numbered(node: &Node) -> bool {
    matches!(node, Node::CaptionNumber(_))
        || matches!(node, Node::Math(math) if math.display && math.number_prefix.is_some())
}

fn highest_offset(nodes: &[Node]) -> u32 {
    let mut highest = 0;
    preorder::visit(nodes, View::All, |node| {
        if let Some(pos) = node.pos() {
            highest = highest.max(pos.end_offset).max(pos.start_offset);
        }
        true
    });
    highest
}

fn assign_missing_position(node: &mut Node, next: &mut u32) {
    if let Some(slot) = node.pos_slot()
        && slot.is_none()
        && let Some(offset) = next.checked_add(1)
    {
        *next = offset;
        *slot = Some(Pos {
            start_line: crate::resolve::fragment::INTERNAL_LINE,
            end_line: crate::resolve::fragment::INTERNAL_LINE,
            start_column: 0,
            end_column: 0,
            start_offset: offset,
            end_offset: offset,
            file: None,
        });
    }
}
