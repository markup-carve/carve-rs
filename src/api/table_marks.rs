//! The column marks a table preservation report judges cells against.

use crate::Arena;
use crate::ast::owned::{Node, Table};
use crate::ast::{TableCellAlign, TableColumnResolvedAlign, TableColumnResolvedValign};
use crate::resolve::table::{convert, layout, resolved_aligns, resolved_valigns};

/// One column: its effective marks, and whether a cell of its own carries
/// none and so falls back to them.
#[derive(Clone, Copy, Default)]
pub(super) struct ColumnMarks {
    pub align: Option<TableColumnResolvedAlign>,
    pub valign: Option<TableColumnResolvedValign>,
    pub align_fallback: bool,
    pub valign_fallback: bool,
}

/// The marks of every column of a table, placed on the resolver's grid so
/// that row spans and empty rows match the rendered table (C2-B-213).
pub(super) struct TableMarks {
    pub columns: Vec<ColumnMarks>,
    /// The column marks a Markdown delimiter row writes, by cell index.
    pub markdown: Vec<Option<TableColumnResolvedAlign>>,
}

impl TableMarks {
    pub(super) const fn empty() -> Self {
        Self {
            columns: Vec::new(),
            markdown: Vec::new(),
        }
    }

    pub(super) fn of(table: &Table) -> Self {
        let arena = Arena::new();
        let borrowed = table.in_arena(&arena);
        let placed = layout(&borrowed);
        let mut columns: Vec<ColumnMarks> = resolved_aligns(&borrowed, &placed)
            .into_iter()
            .zip(resolved_valigns(&borrowed, &placed))
            .zip(table.columns.iter())
            .map(|((align, valign), column)| {
                let authored = match column {
                    Node::TableColumn(column) => Some(column),
                    _ => None,
                };
                ColumnMarks {
                    align: align.or_else(|| authored.and_then(|c| c.resolved_align)),
                    valign: valign.or_else(|| authored.and_then(|c| c.resolved_valign)),
                    ..ColumnMarks::default()
                }
            })
            .collect();
        for p in placed.iter().filter(|p| !p.mark) {
            if let (crate::ast::Node::TableCell(cell), Some(column)) =
                (p.node, columns.get_mut(p.col))
                && cell.span.is_none()
            {
                column.align_fallback |= cell.align.is_none();
                column.valign_fallback |= cell.valign.is_none();
            }
        }
        let markdown = markdown_aligns(table, &columns);
        Self { columns, markdown }
    }

    pub(super) fn markdown_keeps(&self, index: usize, align: TableCellAlign) -> bool {
        self.markdown.get(index).copied().flatten() == Some(convert(align))
    }
}

/// The column marks, or without a full header first row the first cell mark
/// of each index in the body (the Markdown export's delimiter row).
fn markdown_aligns(
    table: &Table,
    columns: &[ColumnMarks],
) -> Vec<Option<TableColumnResolvedAlign>> {
    let mut aligns: Vec<_> = columns.iter().map(|column| column.align).collect();
    let mut rows = table
        .children
        .iter()
        .filter_map(Node::children)
        .flat_map(|children| children.iter())
        .filter_map(|row| match row {
            Node::TableRow(row) => Some(row),
            _ => None,
        })
        .peekable();
    let header = rows.peek().is_some_and(|row| {
        !row.children.is_empty()
            && row
                .children
                .iter()
                .all(|cell| matches!(cell, Node::TableCell(c) if c.header || c.span.is_some()))
    });
    if header {
        return aligns;
    }
    for row in rows {
        for (index, cell) in row.children.iter().enumerate() {
            if aligns.len() <= index {
                aligns.resize(index + 1, None);
            }
            if let (Some(slot @ None), Node::TableCell(cell)) = (aligns.get_mut(index), cell) {
                *slot = cell.align.map(convert);
            }
        }
    }
    aligns
}
