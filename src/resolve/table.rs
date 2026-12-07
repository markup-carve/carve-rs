//! Table layout: the derived span counts of C2-B-172 to C2-B-174 and the
//! resolved column alignment of C2-B-213 and C2-A-089.

use super::Res;
use super::order::addr;
use crate::ast::{
    Node, Table, TableCellAlign, TableCellSpan, TableCellValign, TableColumnResolvedAlign,
    TableColumnResolvedValign,
};
use crate::hash::AddrMap;

/// One cell placed on the grid.
#[derive(Clone, Copy)]
pub struct Placed<'r, 'a> {
    pub node: &'r Node<'a>,
    pub row: usize,
    pub col: usize,
    pub colspan: i64,
    pub rowspan: i64,
    /// A span mark cell, covered by another cell.
    pub mark: bool,
    pub head: bool,
    extended_in: usize,
}

/// The rows of a table in group order, with the group kind of each.
#[must_use]
pub fn rows<'r, 'a>(t: &'r Table<'a>) -> Vec<(&'r Node<'a>, GroupKind)> {
    let mut out = Vec::new();
    for g in t.children.iter() {
        let (kind, rows) = match g {
            Node::TableHead(x) => (GroupKind::Head, &*x.children),
            Node::TableBody(x) => (GroupKind::Body, &*x.children),
            Node::TableFoot(x) => (GroupKind::Foot, &*x.children),
            _ => continue,
        };
        out.extend(
            rows.iter()
                .filter(|r| matches!(r, Node::TableRow(_)))
                .map(|r| (r, kind)),
        );
    }
    out
}

/// The kind of a table group.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GroupKind {
    Head,
    Body,
    Foot,
}

/// Places every cell of `t` on the grid. Where the table holds span marks the
/// counts derive from the marks; otherwise the counts of the tree stand.
#[must_use]
pub fn layout<'r, 'a>(t: &'r Table<'a>) -> Vec<Placed<'r, 'a>> {
    let rows = rows(t);
    let group_starts = group_starts(t);
    let marks = rows
        .iter()
        .any(|(r, _)| cells(r).any(|c| matches!(c, Node::TableCell(x) if x.span.is_some())));
    if !marks {
        return place_rows(&rows, &group_starts, false);
    }
    let derived = place_rows(&rows, &group_starts, true);
    let imported = derived.iter().any(|p| {
        matches!(p.node, Node::TableCell(x) if !p.mark
            && (p.colspan == 1 && x.colspan.unwrap_or(1) > 1
                || p.rowspan == 1 && x.rowspan.unwrap_or(1) > 1))
    });
    if imported {
        place_mixed_rows(&rows, &group_starts)
    } else {
        derived
    }
}

fn group_starts(t: &Table<'_>) -> Vec<bool> {
    let mut starts = Vec::new();
    for group in t.children.iter() {
        if matches!(group, Node::TableHead(_) | Node::TableBody(_) | Node::TableFoot(_)) {
            let mut first = true;
            for row in group.children().into_iter().flatten() {
                if matches!(row, Node::TableRow(_)) {
                    starts.push(first);
                    first = false;
                }
            }
        }
    }
    starts
}

#[derive(Clone, Copy)]
struct PendingSpan {
    owner: usize,
    start: usize,
    rows: usize,
    width: usize,
}

struct Placement<'r, 'a> {
    grid: Vec<Vec<Option<usize>>>,
    placed: Vec<Placed<'r, 'a>>,
    pending: std::collections::BTreeMap<usize, PendingSpan>,
    group_starts: Vec<bool>,
}

impl<'r, 'a> Placement<'r, 'a> {
    fn new(group_starts: &[bool]) -> Self {
        Self { grid: vec![Vec::new(); group_starts.len()], placed: Vec::new(), pending: std::collections::BTreeMap::new(), group_starts: group_starts.to_vec() }
    }

    fn mark(&mut self, base: Placed<'r, 'a>, span: TableCellSpan) {
        let (r, c) = (base.row, base.col);
        let owner = match span {
            TableCellSpan::Colspan => c.checked_sub(1).and_then(|p| at(&self.grid, r, p)),
            TableCellSpan::Rowspan => r.checked_sub(1).and_then(|p| at(&self.grid, p, c)),
        }.filter(|&idx| {
            let Some(cell) = self.placed.get(idx) else { return false };
            if cell.mark { return false; }
            match span {
                TableCellSpan::Colspan => cell.row == r,
                TableCellSpan::Rowspan => self.group_starts.get(r) == Some(&false) && cell.colspan == 1,
            }
        });
        extend(&mut self.placed, owner, span, r);
        let idx = self.placed.len();
        self.placed.push(Placed { mark: true, ..base });
        fill(&mut self.grid, r, c, 1, 1, owner.unwrap_or(idx));
    }

    fn counted(&mut self, base: Placed<'r, 'a>, marks_only: bool) -> usize {
        let Node::TableCell(x) = base.node else { return 1 };
        let cs = if marks_only { 1 } else { x.colspan.unwrap_or(1).max(1) };
        let rs = if marks_only { 1 } else { x.rowspan.unwrap_or(1).max(1) };
        let idx = self.placed.len();
        let (r, c) = (base.row, base.col);
        self.placed.push(Placed { colspan: cs, rowspan: rs, ..base });
        let width = usize::try_from(cs).unwrap_or(1);
        fill(&mut self.grid, r, c, width, usize::try_from(rs).unwrap_or(1), idx);
        width
    }

    fn next_mixed_column(&mut self, row: usize, mut col: usize, mark: Option<TableCellSpan>) -> usize {
        loop {
            while occupied(&self.grid, row, col) { col += 1; }
            let Some(span) = self.pending.get(&col).copied().filter(|p| p.start < row) else { return col };
            self.pending.remove(&col);
            if mark == Some(TableCellSpan::Rowspan) {
                self.import_pending(span, row, col, 1);
                return col;
            }
            self.import_pending(span, row, col, 0);
        }
    }

    fn import_pending(&mut self, span: PendingSpan, row: usize, col: usize, skip: usize) {
        if skip == 0 && let Some(owner) = self.placed.get_mut(span.owner) {
            owner.rowspan = i64::try_from(span.rows).unwrap_or(1);
        }
        for offset in skip..span.width {
            fill(&mut self.grid, row, col + offset, 1, span.start + span.rows - row, span.owner);
        }
    }
}

fn place_mixed_rows<'r, 'a>(rows: &[(&'r Node<'a>, GroupKind)], group_starts: &[bool]) -> Vec<Placed<'r, 'a>> {
    let mut placement = Placement::new(group_starts);
    for (r, (row, kind)) in rows.iter().enumerate() {
        let row_cells: Vec<_> = cells(row).filter(|n| matches!(n, Node::TableCell(_))).collect();
        let mut c = 0;
        for (at_cell, cell) in row_cells.iter().enumerate() {
            let Node::TableCell(x) = cell else { continue };
            c = placement.next_mixed_column(r, c, x.span);
            let base = Placed {
                node: cell, row: r, col: c, colspan: 1, rowspan: 1,
                mark: false, head: *kind == GroupKind::Head, extended_in: r,
            };
            if let Some(span) = x.span {
                placement.mark(base, span);
                c += 1;
                continue;
            }
            let following_marks = row_cells.iter().skip(at_cell + 1)
                .take_while(|next| matches!(next, Node::TableCell(n) if n.span == Some(TableCellSpan::Colspan)))
                .count();
            let width = if following_marks > 0 { 1 } else {
                usize::try_from(x.colspan.unwrap_or(1).max(1)).unwrap_or(1)
            };
            let owner = placement.placed.len();
            placement.placed.push(Placed {
                colspan: if following_marks > 0 { 1 } else { x.colspan.unwrap_or(1).max(1) },
                ..base
            });
            fill(&mut placement.grid, r, c, width, 1, owner);
            let height = usize::try_from(x.rowspan.unwrap_or(1).max(1)).unwrap_or(1);
            if height > 1 {
                placement.pending.insert(c, PendingSpan { owner, start: r, rows: height, width: width + following_marks });
            }
            c += width;
        }
        let stale: Vec<_> = placement.pending.iter().filter(|(_, p)| p.start < r).map(|(&col, _)| col).collect();
        for col in stale {
            if let Some(span) = placement.pending.remove(&col) {
                placement.import_pending(span, r, col, 0);
            }
        }
    }
    placement.placed
}

fn place_rows<'r, 'a>(
    rows: &[(&'r Node<'a>, GroupKind)],
    group_starts: &[bool],
    marks: bool,
) -> Vec<Placed<'r, 'a>> {
    let mut placement = Placement::new(group_starts);
    for (r, (row, kind)) in rows.iter().enumerate() {
        let mut c = 0usize;
        for cell in cells(row) {
            let Node::TableCell(x) = cell else { continue };
            while occupied(&placement.grid, r, c) {
                c += 1;
            }
            let base = Placed {
                node: cell,
                row: r,
                col: c,
                colspan: 1,
                rowspan: 1,
                mark: false,
                head: *kind == GroupKind::Head,
                extended_in: r,
            };
            if let (true, Some(span)) = (marks, x.span) {
                placement.mark(base, span);
                c += 1;
            } else {
                c += placement.counted(base, marks);
            }
        }
    }
    placement.placed
}

fn cells<'r, 'a>(row: &'r Node<'a>) -> impl Iterator<Item = &'r Node<'a>> {
    row.children().into_iter().flatten()
}

fn occupied(grid: &[Vec<Option<usize>>], r: usize, c: usize) -> bool {
    at(grid, r, c).is_some()
}

fn at(grid: &[Vec<Option<usize>>], r: usize, c: usize) -> Option<usize> {
    grid.get(r).and_then(|row| row.get(c)).copied().flatten()
}

fn fill(grid: &mut [Vec<Option<usize>>], r: usize, c: usize, w: usize, h: usize, idx: usize) {
    for row in grid.iter_mut().skip(r).take(h) {
        if row.len() < c + w {
            row.resize(c + w, None);
        }
        for slot in row.iter_mut().skip(c).take(w) {
            *slot = Some(idx);
        }
    }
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

/// The resolved alignment of each column: the mark of the last head cell that
/// starts in it, else the authored `align` (C2-A-089, C2-B-213).
#[must_use]
pub fn resolved_aligns(
    t: &Table<'_>,
    placed: &[Placed<'_, '_>],
) -> Vec<Option<TableColumnResolvedAlign>> {
    let mut out: Vec<Option<TableColumnResolvedAlign>> = vec![None; t.columns.len()];
    for p in placed.iter().filter(|p| p.head && !p.mark) {
        if let (Node::TableCell(x), Some(slot)) = (p.node, out.get_mut(p.col))
            && let Some(a) = x.align
        {
            *slot = Some(convert(a));
        }
    }
    for (slot, col) in out.iter_mut().zip(t.columns.iter()) {
        if let (None, Node::TableColumn(c)) = (&slot, col) {
            *slot = c.align.map(convert_column);
        }
    }
    out
}

pub(crate) fn convert(a: TableCellAlign) -> TableColumnResolvedAlign {
    match a {
        TableCellAlign::Left => TableColumnResolvedAlign::Left,
        TableCellAlign::Right => TableColumnResolvedAlign::Right,
        TableCellAlign::Center => TableColumnResolvedAlign::Center,
    }
}

fn convert_column(a: crate::ast::TableColumnAlign) -> TableColumnResolvedAlign {
    match a {
        crate::ast::TableColumnAlign::Left => TableColumnResolvedAlign::Left,
        crate::ast::TableColumnAlign::Right => TableColumnResolvedAlign::Right,
        crate::ast::TableColumnAlign::Center => TableColumnResolvedAlign::Center,
    }
}

#[must_use]
pub fn resolved_valigns(
    t: &Table<'_>,
    placed: &[Placed<'_, '_>],
) -> Vec<Option<TableColumnResolvedValign>> {
    let mut out = vec![None; t.columns.len()];
    for p in placed.iter().filter(|p| p.head && !p.mark) {
        if let (Node::TableCell(cell), Some(slot)) = (p.node, out.get_mut(p.col))
            && let Some(valign) = cell.valign
        {
            *slot = Some(match valign {
                TableCellValign::Top => TableColumnResolvedValign::Top,
                TableCellValign::Middle => TableColumnResolvedValign::Middle,
                TableCellValign::Bottom => TableColumnResolvedValign::Bottom,
                TableCellValign::Baseline => TableColumnResolvedValign::Baseline,
            });
        }
    }
    for (slot, col) in out.iter_mut().zip(t.columns.iter()) {
        if let (None, Node::TableColumn(col)) = (&slot, col) {
            *slot = col.valign.map(|valign| match valign {
                crate::ast::TableColumnValign::Top => TableColumnResolvedValign::Top,
                crate::ast::TableColumnValign::Middle => TableColumnResolvedValign::Middle,
                crate::ast::TableColumnValign::Bottom => TableColumnResolvedValign::Bottom,
                crate::ast::TableColumnValign::Baseline => TableColumnResolvedValign::Baseline,
            });
        }
    }
    out
}

/// Writes the table results of `n` when it is a table.
pub(super) fn resolve_table(n: &Node, res: &mut AddrMap<usize, Res>) {
    let Node::Table(t) = n else { return };
    if !has_layout_results(t) {
        return;
    }
    let placed = layout(t);
    let marks = placed.iter().any(|p| p.mark);
    if marks {
        for p in placed.iter().filter(|p| !p.mark) {
            let c = (p.colspan > 1).then_some(p.colspan);
            let r = (p.rowspan > 1).then_some(p.rowspan);
            res.insert(addr(p.node), Res::Spans(c, r));
        }
    }
    for ((col, align), valign) in t
        .columns
        .iter()
        .zip(resolved_aligns(t, &placed))
        .zip(resolved_valigns(t, &placed))
    {
        if align.is_some() || valign.is_some() {
            res.insert(addr(col), Res::Aligns(align, valign));
        }
    }
}

/// False when the table holds no span mark and no alignment that a column
/// could resolve to, so the grid has no result to give.
fn has_layout_results(t: &Table<'_>) -> bool {
    let aligned_column = t
        .columns
        .iter()
        .any(|c| matches!(c, Node::TableColumn(x) if x.align.is_some() || x.valign.is_some()));
    if aligned_column {
        return true;
    }
    t.children.iter().any(|g| {
        let (head, rows) = match g {
            Node::TableHead(x) => (true, &*x.children),
            Node::TableBody(x) => (false, &*x.children),
            Node::TableFoot(x) => (false, &*x.children),
            _ => return false,
        };
        rows.iter()
            .filter(|r| matches!(r, Node::TableRow(_)))
            .flat_map(cells)
            .any(|c| {
                matches!(c, Node::TableCell(x)
                    if x.span.is_some() || (head && (x.align.is_some() || x.valign.is_some())))
            })
    })
}
