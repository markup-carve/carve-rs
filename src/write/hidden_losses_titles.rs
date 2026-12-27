//! C2-W-117: a text with a line feed reads back as two nodes in every slot, so a title that is left out does not cover it.

use super::{Scan, id, kind, lose_at, text};
use crate::ast::NodeKind;
use crate::hash::AddrSet;
use crate::view::V;
use crate::write::node::title;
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
        let mut pending: Vec<_> = title(node).into_iter().flatten().map(Some).collect();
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
