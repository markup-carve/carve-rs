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
        let mut row = Vec::new();
        self.push_neighbors(nodes, &mut row);
        let mut before = None;
        for (at, &node) in row.iter().enumerate() {
            if name_field(node).is_some() {
                lose_glued_name(w, node, (before, row.get(at + 1).copied()));
            } else if is_inline_parent(node) {
                self.lose_glued_names(w, children(node));
            }
            before = Some(node);
        }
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

    /// Adds `nodes` to `row`, with the content of each one that leaves only that in the source.
    fn push_neighbors(&self, nodes: Arr<'t>, row: &mut Vec<V<'t>>) {
        for node in nodes.iter() {
            if self.is_transparent(node) {
                let content = list(node, "fallback").unwrap_or_else(|| children(node));
                self.push_neighbors(content, row);
            } else {
                row.push(node);
            }
        }
    }
}

fn lose_glued_name(
    w: &mut Writer<'_>,
    name: V<'_>,
    (before, next): (Option<V<'_>>, Option<V<'_>>),
) {
    let last = |node| {
        let shown = name_field(node).map_or_else(|| text_of(node), |field| s(node, field));
        shown.and_then(|shown| shown.chars().next_back())
    };
    if before.and_then(last).is_some_and(is_word) {
        return lose(w, name, None);
    }
    match next.and_then(text_of).and_then(|next| next.chars().next()) {
        Some(c) if c.is_ascii_alphanumeric() => lose(w, name, name_field(name)),
        Some(c) if !c.is_ascii() && is_word_or_mark(c) => lose(w, name, None),
        _ => {}
    }
}

fn text_of(node: V<'_>) -> Option<&str> {
    (kind(node) == NodeKind::Text).then(|| text(node))
}
