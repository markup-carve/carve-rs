//! Places the cells of a table row by row. Covered columns are ranges, so the
//! work does not grow with a count.

use super::covered::CoveredColumns;
use super::{GroupKind, Placed, cells};
use crate::ast::{Node, TableCell, TableCellSpan};
use std::collections::{BTreeMap, BinaryHeap};
use std::ops::Range;

/// A count reaches at most this column, as in carve-js, and each cell behind it takes one slot: no column overflows.
const LAST_COUNTED_COLUMN: usize = usize::MAX / 4;

/// A row span that the next row decides: a `^` spells it, else it is imported.
#[derive(Clone, Copy)]
struct PendingSpan {
    owner: usize,
    start: usize,
    rows: i64,
    width: usize,
}

/// The columns a cell holds in the last row it reaches.
struct Reach {
    columns: Range<usize>,
    owner: usize,
    /// The position in writing order: a later reach takes a shared column.
    order: usize,
}

/// The owners of the columns of the row above, asked for from left to right.
#[derive(Default)]
struct RowAbove {
    /// By descending start.
    ahead: Vec<Reach>,
    /// The reaches that started, as order, end and owner.
    open: BinaryHeap<(usize, usize, usize)>,
}

impl RowAbove {
    fn new(mut reaches: Vec<Reach>) -> Self {
        reaches.reverse();
        reaches.sort_by_key(|r| std::cmp::Reverse(r.columns.start));
        Self { ahead: reaches, open: BinaryHeap::new() }
    }

    fn owner(&mut self, column: usize) -> Option<usize> {
        while let Some(reach) = self.ahead.pop_if(|r| r.columns.start <= column) {
            self.open.push((reach.order, reach.columns.end, reach.owner));
        }
        while let Some(&(_, end, owner)) = self.open.peek() {
            if end > column {
                return Some(owner);
            }
            self.open.pop();
        }
        None
    }
}

pub(super) struct Placement<'r, 'a, 'g> {
    placed: Vec<Placed<'r, 'a>>,
    covered: CoveredColumns,
    pending: BTreeMap<usize, PendingSpan>,
    group_starts: &'g [bool],
    /// By last row, for the `^` marks below; empty when the table reads none.
    reaches: Vec<Vec<Reach>>,
    above: RowAbove,
    /// The end and the owner of the columns written last in this row.
    left: Option<(usize, usize)>,
}

impl<'r, 'a, 'g> Placement<'r, 'a, 'g> {
    fn new(group_starts: &'g [bool], marks: bool) -> Self {
        let mut reaches = Vec::new();
        if marks {
            reaches.resize_with(group_starts.len(), Vec::new);
        }
        Self {
            placed: Vec::new(),
            covered: CoveredColumns::default(),
            pending: BTreeMap::new(),
            group_starts,
            reaches,
            above: RowAbove::default(),
            left: None,
        }
    }

    fn start_row(&mut self, row: usize) {
        self.left = None;
        let above = row.checked_sub(1).and_then(|r| self.reaches.get_mut(r));
        self.above = above.map_or_else(RowAbove::default, |r| RowAbove::new(std::mem::take(r)));
    }

    fn mark(&mut self, base: Placed<'r, 'a>, span: TableCellSpan) {
        let (r, c) = (base.row, base.col);
        let owner = match span {
            TableCellSpan::Colspan => self.left.filter(|&(end, _)| end == c).map(|(_, owner)| owner),
            TableCellSpan::Rowspan => self.above.owner(c),
        }
        .filter(|&idx| {
            self.placed.get(idx).is_some_and(|cell| {
                !cell.mark
                    && match span {
                        TableCellSpan::Colspan => cell.row == r,
                        TableCellSpan::Rowspan => {
                            self.group_starts.get(r) == Some(&false) && cell.colspan == 1
                        }
                    }
            })
        });
        extend(&mut self.placed, owner, span, r);
        let idx = self.placed.len();
        self.placed.push(Placed { mark: true, ..base });
        self.write(r, c..c + 1, 1, owner.unwrap_or(idx));
    }

    /// Places a cell by its counts and returns the first column behind it.
    fn counted(&mut self, base: Placed<'r, 'a>) -> usize {
        let columns = counted_columns(base.col, base.colspan);
        let end = columns.end;
        let idx = self.placed.len();
        self.placed.push(base);
        self.write(base.row, columns, slots(base.rowspan), idx);
        end
    }

    /// Gives `columns` to `owner` in `height` rows from the current `row` on.
    fn write(&mut self, row: usize, columns: Range<usize>, height: usize, owner: usize) {
        self.left = Some((columns.end, owner));
        let end_row = row.saturating_add(height);
        if height > 1 {
            self.covered.cover(&columns, end_row);
        }
        self.reach(columns, end_row, owner);
    }

    fn reach(&mut self, columns: Range<usize>, end_row: usize, owner: usize) {
        if let Some(reaches) = self.reaches.get_mut(end_row - 1) {
            let order = reaches.len();
            reaches.push(Reach { columns, owner, order });
        }
    }

    fn next_mixed_column(&mut self, row: usize, mut col: usize, mark: Option<TableCellSpan>) -> usize {
        loop {
            col = self.covered.first_free(col, row);
            let Some(span) = self.pending.get(&col).copied().filter(|p| p.start < row) else {
                return col;
            };
            self.pending.remove(&col);
            if mark == Some(TableCellSpan::Rowspan) {
                self.import_pending(span, col, 1);
                return col;
            }
            self.import_pending(span, col, 0);
        }
    }

    fn import_pending(&mut self, span: PendingSpan, col: usize, skip: usize) {
        if skip == 0 && let Some(owner) = self.placed.get_mut(span.owner) {
            owner.rowspan = span.rows;
        }
        let columns = col + skip..col + span.width;
        if columns.is_empty() {
            return;
        }
        let end_row = span.start.saturating_add(slots(span.rows));
        self.covered.cover(&columns, end_row);
        self.reach(columns, end_row, span.owner);
    }

    /// Places a cell of a table that holds marks and counts no mark spells.
    /// `following_marks` is the number of `<` behind it.
    fn mixed(&mut self, base: Placed<'r, 'a>, x: &TableCell<'a>, following_marks: usize) -> usize {
        let colspan = if following_marks > 0 { 1 } else { count(x.colspan) };
        let owner = self.placed.len();
        let end = self.counted(Placed { colspan, ..base });
        let rows = count(x.rowspan);
        if rows > 1 {
            let width = end - base.col + following_marks;
            self.pending.insert(base.col, PendingSpan { owner, start: base.row, rows, width });
        }
        end
    }

    /// Imports the row spans from above that the row did not reach.
    fn finish_mixed_row(&mut self, row: usize) {
        let stale: Vec<_> = self.pending.iter().filter(|(_, p)| p.start < row).map(|(&col, _)| col).collect();
        for col in stale {
            if let Some(span) = self.pending.remove(&col) {
                self.import_pending(span, col, 0);
            }
        }
    }
}

fn count(supplied: Option<i64>) -> i64 {
    supplied.unwrap_or(1).max(1)
}

fn slots(count: i64) -> usize {
    usize::try_from(count).unwrap_or(usize::MAX)
}

fn counted_columns(start: usize, count: i64) -> Range<usize> {
    let end = start.saturating_add(slots(count)).min(LAST_COUNTED_COLUMN);
    start..end.max(start + 1)
}

fn base<'r, 'a>(node: &'r Node<'a>, row: usize, col: usize, kind: GroupKind) -> Placed<'r, 'a> {
    Placed {
        node,
        row,
        col,
        colspan: 1,
        rowspan: 1,
        mark: false,
        head: kind == GroupKind::Head,
        extended_in: row,
    }
}

/// Places a table with marks beside counts that no mark spells.
pub(super) fn place_mixed_rows<'r, 'a>(
    rows: &[(&'r Node<'a>, GroupKind)],
    group_starts: &[bool],
) -> Vec<Placed<'r, 'a>> {
    let mut placement = Placement::new(group_starts, true);
    for (r, (row, kind)) in rows.iter().enumerate() {
        placement.start_row(r);
        let row_cells: Vec<_> = cells(row).filter(|n| matches!(n, Node::TableCell(_))).collect();
        let mut c = 0;
        for (at_cell, cell) in row_cells.iter().enumerate() {
            let Node::TableCell(x) = cell else { continue };
            c = placement.next_mixed_column(r, c, x.span);
            let base = base(cell, r, c, *kind);
            if let Some(span) = x.span {
                placement.mark(base, span);
                c += 1;
                continue;
            }
            let following_marks = row_cells.iter().skip(at_cell + 1)
                .take_while(|next| matches!(next, Node::TableCell(n) if n.span == Some(TableCellSpan::Colspan)))
                .count();
            c = placement.mixed(base, x, following_marks);
        }
        placement.finish_mixed_row(r);
    }
    placement.placed
}

/// Places a table by its marks alone or by its counts alone.
pub(super) fn place_rows<'r, 'a>(
    rows: &[(&'r Node<'a>, GroupKind)],
    group_starts: &[bool],
    marks: bool,
) -> Vec<Placed<'r, 'a>> {
    let mut placement = Placement::new(group_starts, marks);
    for (r, (row, kind)) in rows.iter().enumerate() {
        placement.start_row(r);
        let mut c = 0usize;
        for cell in cells(row) {
            let Node::TableCell(x) = cell else { continue };
            c = placement.covered.first_free(c, r);
            let base = base(cell, r, c, *kind);
            c = match x.span {
                Some(span) if marks => {
                    placement.mark(base, span);
                    c + 1
                }
                _ if marks => placement.counted(base),
                _ => placement.counted(Placed {
                    colspan: count(x.colspan),
                    rowspan: count(x.rowspan),
                    ..base
                }),
            };
        }
    }
    placement.placed
}

/// A valid mark adds one to the count of the cell it joins; several marks of
/// one row under a wide cell extend its row span once.
fn extend(placed: &mut [Placed<'_, '_>], owner: Option<usize>, span: TableCellSpan, r: usize) {
    let Some(o) = owner.and_then(|o| placed.get_mut(o)) else {
        return;
    };
    match span {
        TableCellSpan::Colspan => o.colspan += 1,
        TableCellSpan::Rowspan => {
            if o.extended_in < r {
                o.rowspan += 1;
                o.extended_in = r;
            }
        }
    }
}
