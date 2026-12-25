//! Pairs of delimiters whose content writes nothing.

use crate::ast::owned::{Children, Node};

/// `inline::edges::holds_nothing` on the owned tree, without a pair that keeps its attribute block.
pub(super) fn is_empty_pair(node: &Node) -> bool {
    bare_pair(node).is_some_and(|content| content.iter().all(writes_nothing))
}

fn writes_nothing(node: &Node) -> bool {
    match node {
        Node::Text(text) => text.value.is_empty(),
        Node::SmallCaps(caps) => caps.children.iter().all(writes_nothing),
        _ => false,
    }
}

/// The content of a pair of delimiters without an attribute block.
fn bare_pair(node: &Node) -> Option<&Children> {
    macro_rules! pair {
        ($pair:expr) => {
            ($pair.attrs.is_none() && $pair.lang.is_none()).then_some(&$pair.children)
        };
    }
    match node {
        Node::Strong(node) => pair!(node),
        Node::Emphasis(node) => pair!(node),
        Node::Underline(node) => pair!(node),
        Node::Highlight(node) => pair!(node),
        Node::Superscript(node) => pair!(node),
        Node::Subscript(node) => pair!(node),
        Node::Insert(node) => pair!(node),
        Node::Delete(node) => pair!(node),
        Node::Strike(node) => pair!(node),
        _ => None,
    }
}
