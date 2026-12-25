//! C2-W-067: no mark crosses a row of a pipe table (C2-B-223), so a mark around a hard break of a cell is written as one
//! mark on each side of the break.

use super::{Flat, Out, is_table_cell};
use crate::ast::NodeKind;
use crate::view::V;
use crate::write::node::{N, attrs, children, kind, text};

/// Whether a node of `kind` can close before a break and open again behind it. A note or an extension would become two.
pub(in crate::write) const fn is_mark(kind: NodeKind) -> bool {
    matches!(
        kind,
        NodeKind::Emphasis
            | NodeKind::Strong
            | NodeKind::Underline
            | NodeKind::Strike
            | NodeKind::Highlight
            | NodeKind::Superscript
            | NodeKind::Subscript
            | NodeKind::Insert
            | NodeKind::Delete
            | NodeKind::Span
            | NodeKind::Link
            | NodeKind::SmallCaps
    )
}

/// Whether a hard break stands below the mark `node`, with only marks between the two.
pub(in crate::write) fn holds_break(node: V<'_>) -> bool {
    is_mark(kind(node))
        && children(node)
            .iter()
            .any(|child| kind(child) == NodeKind::HardBreak || holds_break(child))
}

/// Whether `slot` is a cell with a mark around a hard break.
pub(super) fn has_split_mark(slot: V<'_>) -> bool {
    is_table_cell(slot)
        && children(slot).single().is_some_and(|block| {
            kind(block) == NodeKind::CellParagraph && children(block).iter().any(holds_break)
        })
}

fn is_hard_break(node: &Out<'_>) -> bool {
    matches!(node, Out::Kept(node) if kind(*node) == NodeKind::HardBreak)
}

/// Whether `nodes` write nothing but spaces, which the edge of a fragment drops.
fn is_blank(nodes: &[Out<'_>]) -> bool {
    nodes.iter().all(|node| {
        matches!(node, Out::Kept(node) if kind(*node) == NodeKind::Text
            && attrs(*node).is_none()
            && text(*node).trim_matches([' ', '\t']).is_empty())
    })
}

impl<'t> Flat<'t> {
    /// The content of the cell `slot` with the marks around each hard break split.
    pub(super) fn split_cell(&mut self, slot: N<'t>) -> Vec<Out<'t>> {
        let mut out = Vec::new();
        for block in children(slot) {
            for node in children(block) {
                self.split_mark(node, &mut out);
            }
        }
        out
    }

    /// Appends `node`, or its parts and the hard breaks between them.
    fn split_mark(&mut self, node: N<'t>, out: &mut Vec<Out<'t>>) {
        if !is_mark(kind(node)) {
            out.push(Out::Kept(node));
            return;
        }
        let mut content = Vec::new();
        for child in children(node) {
            self.split_mark(child, &mut content);
        }
        if !content.iter().any(is_hard_break) {
            out.push(Out::Kept(node));
            return;
        }
        self.lost.push((node, None));
        let mut first = true;
        let mut part = Vec::new();
        let mut close = |part: &mut Vec<Out<'t>>, out: &mut Vec<Out<'t>>| {
            let content = std::mem::take(part);
            if !is_blank(&content) {
                out.push(Out::Part {
                    node,
                    content,
                    first,
                });
                first = false;
            }
        };
        for child in content {
            if is_hard_break(&child) {
                close(&mut part, out);
                out.push(child);
            } else {
                part.push(child);
            }
        }
        close(&mut part, out);
    }
}
