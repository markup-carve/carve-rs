//! C2-W-067: no mark crosses a row of a pipe table (C2-B-223), so a mark around a hard break of a cell is written as one
//! mark on each side of the break.

use super::{Flat, Out, is_table_cell};
use crate::ast::NodeKind;
use crate::view::{Arr, V};
use crate::write::inline::holds_nothing;
use crate::write::node::{N, attrs, children, id, kind, list, text};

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
            kind(block) == NodeKind::CellParagraph && children(block).iter().any(is_split)
        })
}

/// Whether `node`, which stands in the row, is a mark around a hard break or a ruby with one in a base.
fn is_split(node: V<'_>) -> bool {
    holds_break(node)
        || ruby_pairs(node)
            .iter()
            .any(|pair| slot(pair, "base").iter().any(is_split))
}

/// The pairs of the ruby `node`; any other node has none.
pub(super) fn ruby_pairs(node: V<'_>) -> Arr<'_> {
    if kind(node) == NodeKind::Ruby {
        slot(node, "pairs")
    } else {
        Arr::empty()
    }
}

pub(super) fn slot<'v>(node: V<'v>, field: &str) -> Arr<'v> {
    list(node, field).unwrap_or_else(Arr::empty)
}

/// Whether `nodes` write nothing but spaces, which the edge of a fragment drops.
fn is_blank(nodes: &[Out<'_>]) -> bool {
    nodes.iter().all(|node| {
        let Out::Kept(node) = node else { return false };
        holds_nothing(*node)
            || (kind(*node) == NodeKind::Text
                && attrs(*node).is_none()
                && text(*node).trim_matches([' ', '\t']).is_empty())
    })
}

impl<'t> Flat<'t> {
    /// Whether `node` is a hard break that starts a row or ends the cell.
    fn is_row_break(&self, node: &Out<'_>) -> bool {
        matches!(node, Out::Kept(node) if kind(*node) == NodeKind::HardBreak && !self.past.contains(&id(*node)))
    }

    /// The content of the cell `slot` with the marks around each hard break split.
    pub(super) fn split_cell(&mut self, slot: N<'t>) -> Vec<Out<'t>> {
        let mut out = Vec::new();
        for block in children(slot) {
            for node in children(block) {
                self.split_in_row(node, &mut out);
            }
        }
        out
    }

    /// Appends `node` of the row, split. C2-A-175: a ruby base is written flat into the row, so a mark in it splits as
    /// one of the cell does. A ruby inside a mark stays whole, since the mark around it would cross the row.
    fn split_in_row(&mut self, node: N<'t>, out: &mut Vec<Out<'t>>) {
        if ruby_pairs(node).is_empty() || !is_split(node) {
            self.split_mark(node, out);
            return;
        }
        let bases = ruby_pairs(node).iter().map(|pair| {
            let base = slot(pair, "base");
            base.iter().any(is_split).then(|| {
                let mut content = Vec::new();
                for child in base {
                    self.split_in_row(child, &mut content);
                }
                content
            })
        });
        let bases = bases.collect();
        out.push(Out::Ruby(node, bases));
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
        if !content.iter().any(|node| self.is_row_break(node)) {
            out.push(Out::Kept(node));
            return;
        }
        self.lost.push((node, None));
        let breaks: Vec<_> = content.iter().map(|node| self.is_row_break(node)).collect();
        let mut first = true;
        let mut part = Vec::new();
        let lost = &mut self.lost;
        let mut close = |part: &mut Vec<Out<'t>>, out: &mut Vec<Out<'t>>| {
            let content = std::mem::take(part);
            if is_blank(&content) {
                lost.extend(content.iter().filter_map(|node| match node {
                    Out::Kept(node) if holds_nothing(*node) => Some((*node, None)),
                    _ => None,
                }));
            } else {
                out.push(Out::Part {
                    node,
                    content,
                    first,
                });
                first = false;
            }
        };
        for (child, is_break) in content.into_iter().zip(breaks) {
            if is_break {
                close(&mut part, out);
                out.push(child);
            } else {
                part.push(child);
            }
        }
        close(&mut part, out);
    }
}
