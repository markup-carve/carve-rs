//! Ancestor questions about many nodes, answered in one walk of the tree.

use comrak::arena_tree::NodeEdge;
use comrak::nodes::Node;

/// The nodes of `root` in document order, each with the nearest node around it that `is` accepts.
pub(in crate::api) fn enclosing<'a>(
    root: Node<'a>,
    is: impl Fn(Node<'a>) -> bool,
) -> impl Iterator<Item = (Node<'a>, Option<Node<'a>>)> {
    let mut open: Vec<Node<'a>> = Vec::new();
    root.traverse().filter_map(move |edge| match edge {
        NodeEdge::Start(node) => {
            let around = open.last().copied();
            if is(node) {
                open.push(node);
            }
            Some((node, around))
        }
        NodeEdge::End(node) => {
            open.pop_if(|last| std::ptr::eq(*last, node));
            None
        }
    })
}
