//! Table layout: the derived span counts of C2-B-172 to C2-B-174 and the
//! resolved column alignment of C2-B-213 and C2-A-089.

mod covered;
mod placement;

use self::placement::{place_mixed_rows, place_rows};
use super::Res;
use super::order::addr;
use crate::ast::{
    Node, Table, TableCellAlign, TableCellValign, TableColumnResolvedAlign,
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

fn cells<'r, 'a>(row: &'r Node<'a>) -> impl Iterator<Item = &'r Node<'a>> {
    row.children().into_iter().flatten()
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
