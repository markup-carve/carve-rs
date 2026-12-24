//! Pairs of delimiters whose content writes nothing.

use crate::ast::owned::{Children, Node};

/// `inline::edges::holds_nothing` on the owned tree, without a pair that keeps its attribute block.
pub(super) fn is_empty_pair(node: &Node) -> bool {
    pair(node).is_some_and(|(content, bare)| bare && content.iter().all(holds_nothing))
}

fn holds_nothing(node: &Node) -> bool {
    match node {
        Node::Text(text) => text.value.is_empty(),
        Node::SmallCaps(caps) => caps.children.iter().all(holds_nothing),
        _ => pair(node).is_some_and(|(content, _)| content.iter().all(holds_nothing)),
    }
}

/// The content of a pair of delimiters, and whether the pair has no attribute block.
fn pair(node: &Node) -> Option<(&Children, bool)> {
    macro_rules! pair {
        ($pair:expr) => {
            Some((
                &$pair.children,
                $pair.attrs.is_none() && $pair.lang.is_none(),
            ))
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
