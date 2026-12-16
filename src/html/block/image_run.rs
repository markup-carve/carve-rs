use super::{Node, Renderer, addr};
use crate::hash::AddrSet;
use crate::html::inline::hide_comment_lines;
use crate::options::SoftBreak;

impl Renderer<'_, '_> {
    /// C2-H-018 checks the visible run. A break on a comment-only line
    /// disappears under C2-H-069, even when it would otherwise write a br.
    pub(super) fn is_image_run(&self, nodes: &[Node]) -> bool {
        if !nodes.iter().any(|n| matches!(n, Node::Image(_)))
            || !self.profile_allows_type("image", false)
        {
            return false;
        }
        let mut hidden = AddrSet::default();
        if !self.past_bound() {
            hide_comment_lines(nodes, &mut hidden);
        }
        nodes.iter().all(|node| match node {
            Node::Image(i) => i.src.is_some() || i.key.is_none(),
            Node::Comment(_) => true,
            Node::Text(t) => t.value.trim_ascii().is_empty(),
            Node::SoftBreak(_) if self.opts.soft_break != SoftBreak::Br => true,
            Node::SoftBreak(_) | Node::HardBreak(_) => hidden.contains(&addr(node)),
            _ => false,
        })
    }
}
