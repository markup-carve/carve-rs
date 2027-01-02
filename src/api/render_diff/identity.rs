//! Stable identities for the numbered nodes of diff fragments.

use super::Tree;
use crate::ast::owned::{Node, Pos};
use crate::ast::preorder::{self, View};
use std::collections::HashSet;

/// A fragment finds the number of a node by its position. Where nodes have none, or a file that is included twice gives
/// two of them the same one, each gets a position of its own.
pub(super) fn stable_fragment_positions(mut tree: Tree) -> (Tree, bool) {
    let children = &tree.document().children;
    if !preorder::any(children, View::All, is_numbered) {
        return (tree, false);
    }
    let mut taken = HashSet::new();
    let unstable = |node: &Node| node.pos().is_none() || is_repeated(node, &mut taken);
    if !preorder::any(children, View::All, unstable) {
        return (tree, false);
    }
    tree.document.with_mut(|document| {
        let mut next = highest_offset(&document.children);
        let mut taken = HashSet::new();
        preorder::visit_mut(&mut document.children, View::All, |node| {
            if is_repeated(node, &mut taken)
                && let Some(slot) = node.pos_slot()
            {
                *slot = None;
            }
            assign_missing_position(node, &mut next);
            true
        });
    });
    tree.json = std::sync::OnceLock::new();
    (tree, true)
}

/// Whether `node` is numbered and stands where one of `taken` does.
fn is_repeated(node: &Node, taken: &mut HashSet<(u32, u32)>) -> bool {
    let pos = node.pos().filter(|_| is_numbered(node));
    pos.is_some_and(|pos| !taken.insert((pos.start_offset, pos.end_offset)))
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
