//! C2-L-035: the source of a row must not grow with its breaks times its columns, so past a number of empty cells the
//! breaks that would start continuation rows are written as spaces.

use super::cell_marks::{is_mark, ruby_pairs, slot};
use super::{Flat, Out, Pool, is_table_cell};
use crate::ast::NodeKind;
use crate::hash::AddrSet;
use crate::view::{Arr, V};
use crate::write::facts;
use crate::write::inline::holds_nothing;
use crate::write::node::{
    N, attrs, children, for_each_slot, id, is_inline_parent, kind, list, text,
};
use crate::write::note_pairs::writes_fallback;
use crate::write::state::Writer;

/// The empty cells that the generated continuation rows of one row may hold.
pub(in crate::write) const EMPTY_CELLS: usize = 10_000;

/// Where the walk stands.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Host {
    /// In the row itself or in the base of a ruby there: a break splits the marks around it.
    Row,
    /// In small caps of the row. A ruby in them stays whole.
    Caps,
    /// In a mark, which a ruby or a fallback does not split.
    Mark,
    /// In content whose marks no break splits.
    Whole,
}

impl Host {
    /// The place of the content of small caps, which have no mark of their own.
    fn in_caps(self) -> Self {
        if self == Self::Row { Self::Caps } else { self }
    }
}

/// The hard breaks of one cell that start a continuation row no record holds.
struct RowBreaks<'s> {
    /// The nodes at which a recorded row starts.
    starts: &'s AddrSet<usize>,
    found: Vec<usize>,
    /// The last break, until content behind it shows that it starts a row.
    open: Option<usize>,
}

impl RowBreaks<'_> {
    fn read(&mut self, nodes: Arr<'_>, host: Host) {
        for node in nodes {
            self.node(node, host);
        }
    }

    fn node(&mut self, node: V<'_>, host: Host) {
        if self.starts.contains(&id(node)) {
            self.open = None;
        }
        if kind(node) == NodeKind::HardBreak {
            self.close();
            self.open = Some(id(node));
        } else if !self.enter(node, host) && holds_content(node) {
            self.close();
        }
    }

    /// Reads the content of a form that a break can stand in. False for any other node.
    fn enter(&mut self, node: V<'_>, host: Host) -> bool {
        if holds_nothing(node) {
            return true;
        }
        match kind(node) {
            NodeKind::SmallCaps => self.read(children(node), host.in_caps()),
            k if matches!(host, Host::Row | Host::Caps) && is_mark(k) => {
                self.read(children(node), Host::Mark);
            }
            _ if host == Host::Mark => return false,
            NodeKind::Ruby => {
                let host = if host == Host::Row { host } else { Host::Whole };
                for pair in ruby_pairs(node) {
                    self.read(slot(pair, "base"), host);
                    // The parentheses around the annotation are content.
                    self.close();
                }
            }
            NodeKind::InlineExtension if writes_fallback(node) => {
                let content = list(node, "fallback").unwrap_or_else(|| children(node));
                self.read(content, Host::Whole);
            }
            _ => return false,
        }
        true
    }

    /// Reads the content that stands for the blocks of a cell.
    fn read_joined(&mut self, content: &[Out<'_>], host: Host) {
        for out in content {
            match out {
                Out::Text(value) if value.trim_matches([' ', '\t']).is_empty() => {}
                Out::Kept(node) => self.node(*node, host),
                Out::Parent(node, inner) if kind(*node) == NodeKind::SmallCaps => {
                    self.read_joined(inner, host.in_caps());
                }
                Out::Parent(node, inner) if is_mark(kind(*node)) => {
                    self.read_joined(inner, Host::Mark);
                }
                // The fallback is written as it stands in the tree, and not the joined children.
                Out::Parent(node, _) if list(*node, "fallback").is_some() => self.node(*node, host),
                _ => self.close(),
            }
        }
    }

    fn close(&mut self) {
        self.found.extend(self.open.take());
    }
}

/// An empty text, a text of only spaces and tabs, and a soft break are no content behind a break.
fn holds_content(node: V<'_>) -> bool {
    match kind(node) {
        NodeKind::SoftBreak => false,
        NodeKind::Text => attrs(node).is_some() || !text(node).trim_matches([' ', '\t']).is_empty(),
        _ => true,
    }
}

/// Whether a break may stand in `nodes`: false only where none does.
pub(in crate::write) fn may_hold_break(nodes: Arr<'_>) -> bool {
    nodes.iter().any(|node| match kind(node) {
        NodeKind::Text => false,
        NodeKind::HardBreak | NodeKind::Ruby | NodeKind::InlineExtension => true,
        _ => may_hold_break(children(node)),
    })
}

/// The breaks of each cell of a row that has some, with the columns of the row.
struct BrokenRow {
    cells: Vec<Vec<usize>>,
    width: usize,
}

impl BrokenRow {
    /// The cells of the generated rows, the filled ones included.
    fn generated(&self) -> usize {
        let rows = self.cells.iter().map(Vec::len).max().unwrap_or(0);
        rows.saturating_mul(self.width)
    }

    fn is_past(&self) -> bool {
        let filled: usize = self.cells.iter().map(Vec::len).sum();
        self.generated().saturating_sub(filled) > EMPTY_CELLS
    }
}

/// The nodes of `doc` at whose start the record `layout` starts a row.
fn recorded_starts<'t>(doc: N<'t>, pool: &'t Pool, layout: &[facts::Entry]) -> AddrSet<usize> {
    let mut w = Writer::new(pool, false);
    facts::read(&mut w, doc, layout);
    let mut starts = w.wrap_starts.unwrap_or_default();
    let points = w.wrap_points.unwrap_or_default();
    starts.extend(
        points
            .into_iter()
            .filter(|(_, points)| points.first() == Some(&0))
            .map(|(text, _)| text),
    );
    starts
}

/// Whether a row of the parse `doc` may be past the limit. In a parse a break of a cell stands in no other form
/// (C2-B-223).
pub(in crate::write) fn may_pass_row_limit(doc: N<'_>) -> bool {
    let mut pending = vec![doc];
    while let Some(node) = pending.pop() {
        if kind(node) == NodeKind::TableRow {
            let cells = children(node);
            let breaks = |cell| children(cell).first().map_or(0, hard_breaks);
            let rows = cells.iter().map(breaks).max().unwrap_or(0);
            if rows.saturating_mul(cells.len()) > EMPTY_CELLS {
                return true;
            }
        } else if !is_inline_parent(node) {
            for_each_slot(node, false, &mut |nodes, _, _| pending.extend(nodes.iter()));
        }
    }
    false
}

fn hard_breaks(block: V<'_>) -> usize {
    let nodes = children(block).iter();
    nodes
        .filter(|node| kind(*node) == NodeKind::HardBreak)
        .count()
}

impl<'t> Flat<'t> {
    /// Notes the breaks of each row in `rows` that is past the limit. The cells with blocks are joined already.
    pub(super) fn limit_rows(
        &mut self,
        (doc, pool): (N<'t>, &'t Pool),
        rows: &[N<'t>],
        layout: Option<&[facts::Entry]>,
    ) {
        let mut broken = self.broken_rows(rows, &AddrSet::default());
        // A record takes breaks from both sides of the difference, so only the generated cells are an upper bound.
        if !broken.iter().any(|row| row.generated() > EMPTY_CELLS) {
            return;
        }
        if let Some(layout) = layout {
            broken = self.broken_rows(rows, &recorded_starts(doc, pool, layout));
        }
        let past = broken.into_iter().filter(BrokenRow::is_past);
        self.past = past.flat_map(|row| row.cells).flatten().collect();
    }

    /// Adds each cell with a break past the limit that is no slot yet.
    pub(super) fn add_limited(&mut self, rows: &[N<'t>]) {
        if self.past.is_empty() {
            return;
        }
        for cell in rows.iter().flat_map(|row| children(*row)) {
            if self.slot(cell).is_none() && !self.cell_breaks(cell, &AddrSet::default()).is_empty()
            {
                self.add(cell, None);
            }
        }
    }

    fn cell_breaks(&self, cell: N<'t>, starts: &AddrSet<usize>) -> Vec<usize> {
        let mut breaks = RowBreaks {
            starts,
            found: Vec::new(),
            open: None,
        };
        if let Some(joined) = self.slot(cell) {
            breaks.read_joined(&joined.content, Host::Row);
        } else if let Some(block) = children(cell).single() {
            let nodes = children(block);
            if kind(block) == NodeKind::CellParagraph && may_hold_break(nodes) {
                breaks.read(nodes, Host::Row);
            }
        }
        breaks.found
    }

    fn broken_rows(&self, rows: &[N<'t>], starts: &AddrSet<usize>) -> Vec<BrokenRow> {
        rows.iter()
            .filter_map(|row| {
                let cells = children(*row);
                let breaks: Vec<_> = cells
                    .iter()
                    .filter(|cell| is_table_cell(*cell))
                    .map(|cell| self.cell_breaks(cell, starts))
                    .filter(|breaks| !breaks.is_empty())
                    .collect();
                (!breaks.is_empty()).then(|| BrokenRow {
                    cells: breaks,
                    width: cells.len(),
                })
            })
            .collect()
    }
}
