//! Pairs of delimiters whose content writes nothing.

use super::unwritten_wrapper;
use crate::ast::owned::{Children, Node};

/// `inline::edges::holds_nothing` on the owned tree.
pub(super) fn is_empty_pair(node: &Node) -> bool {
    pair_content(node).is_some_and(|content| content.iter().all(writes_nothing))
}

fn writes_nothing(node: &Node) -> bool {
    if let Some((_, content)) = unwritten_wrapper(node) {
        return content.iter().all(writes_nothing);
    }
    match node {
        Node::Text(text) => text.value.is_empty(),
        _ => is_empty_pair(node),
    }
}

/// The content of a pair of delimiters.
fn pair_content(node: &Node) -> Option<&Children> {
    match node {
        Node::Strong(node) => Some(&node.children),
        Node::Emphasis(node) => Some(&node.children),
        Node::Underline(node) => Some(&node.children),
        Node::Highlight(node) => Some(&node.children),
        Node::Superscript(node) => Some(&node.children),
        Node::Subscript(node) => Some(&node.children),
        Node::Insert(node) => Some(&node.children),
        Node::Delete(node) => Some(&node.children),
        Node::Strike(node) => Some(&node.children),
        _ => None,
    }
}
