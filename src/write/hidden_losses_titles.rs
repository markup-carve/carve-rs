//! C2-W-117: a text with a line feed reads back as two nodes in every slot, so neither a title that is left out nor a lost
//! mark around it covers it.

use super::{Line, Scan, Within, id, is_marked, kind, lose_at, text};
use crate::ast::NodeKind;
use crate::hash::AddrSet;
use crate::view::{Arr, V};
use crate::write::inline::is_inline_node;
use crate::write::node::{children, is_inline_parent, title};
use crate::write::state::Writer;

/// The nodes that `w` wrote without their title.
pub(super) fn lost_in(w: &Writer<'_>) -> AddrSet<usize> {
    let titles = (w.sp.losses.iter()).filter(|loss| loss.step.as_deref() == Some("/title"));
    titles.filter_map(|loss| loss.node).collect()
}

impl<'t> Scan<'t> {
    /// Reports each text with a line feed in the lost title of `node`. That of a code block is a plain string.
    pub(super) fn lose_title_texts(&self, w: &mut Writer<'_>, node: V<'t>) {
        let is_inline = kind(node) != NodeKind::CodeBlock && !self.is_lost(node);
        if !is_inline || !self.lost_titles.contains(&id(node)) {
            return;
        }
        self.lose_broken_texts(w, title(node).unwrap_or_else(Arr::empty));
    }

    /// Reports each text with a line feed in the lost inline `node`, whose content still stands in the source. In a line
    /// block the line feed ends the line, and only the mark is lost (C2-A-069).
    pub(super) fn lose_marked_texts(&self, w: &mut Writer<'_>, node: V<'t>, line: Line) {
        if line.within == Within::LineBlock {
            return;
        }
        let is_text_left = is_inline_node(kind(node)) && is_inline_parent(node) && is_marked(node);
        if is_text_left && self.is_lost(node) && !self.is_transparent(node) {
            self.lose_broken_texts(w, children(node));
        }
    }

    fn lose_broken_texts(&self, w: &mut Writer<'_>, nodes: Arr<'t>) {
        let mut pending: Vec<_> = nodes.iter().map(Some).collect();
        while let Some(below) = pending.pop().flatten() {
            if kind(below) == NodeKind::Text
                && let Some(at) = text(below).find('\n')
            {
                lose_at(w, below, Some("value"), Some(at));
            }
            self.push_written(below, &mut pending, &mut AddrSet::default());
        }
    }
}
