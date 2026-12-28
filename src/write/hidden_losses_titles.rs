//! C2-W-117: a text with a line feed reads back as two nodes in every slot, so neither a title that is left out nor a lost
//! mark around it covers it.

use super::{Line, Scan, Within, id, is_marked, kind, lose, lose_at, text};
use crate::ast::NodeKind;
use crate::chars::{is_word, is_word_or_mark};
use crate::hash::AddrSet;
use crate::view::{Arr, V};
use crate::write::inline::is_inline_node;
use crate::write::node::{children, is_inline_parent, list, name_field, s, title};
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
        let nodes = title(node).unwrap_or_else(Arr::empty);
        self.lose_broken_texts(w, nodes);
        self.lose_glued_names(w, nodes);
    }

    /// Reports each mention and tag in `nodes` that no source holds beside its neighbors (C2-I-090, C2-I-092).
    fn lose_glued_names(&self, w: &mut Writer<'_>, nodes: Arr<'t>) {
        let mut before = None;
        for (at, node) in nodes.iter().enumerate() {
            let next = nodes.get(at + 1);
            if name_field(node).is_some() {
                self.lose_glued_name(w, node, (before, next));
            } else if is_inline_parent(node) {
                self.lose_glued_names(w, children(node));
            }
            before = self.shown(node).and_then(|shown| shown.chars().next_back());
        }
    }

    fn lose_glued_name(
        &self,
        w: &mut Writer<'_>,
        name: V<'t>,
        (before, next): (Option<char>, Option<V<'t>>),
    ) {
        if before.is_some_and(is_word) {
            return lose(w, name, None);
        }
        // The sigil of another name ends this one.
        let next = next.filter(|next| name_field(*next).is_none());
        let next = next.and_then(|next| self.shown(next)?.chars().next());
        match next {
            Some(c) if c.is_ascii_alphanumeric() => lose(w, name, name_field(name)),
            Some(c) if !c.is_ascii() && is_word_or_mark(c) => lose(w, name, None),
            _ => {}
        }
    }

    /// The text that stands in the source for `node`, if that is not markup. A lost extension leaves its fallback.
    fn shown(&self, node: V<'t>) -> Option<&'t str> {
        if let Some(field) = name_field(node) {
            return s(node, field);
        }
        let left = match kind(node) {
            NodeKind::InlineExtension if self.is_lost(node) => list(node, "fallback")?.get(0)?,
            _ => node,
        };
        (kind(left) == NodeKind::Text).then(|| text(left))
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
