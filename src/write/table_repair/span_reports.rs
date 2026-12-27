//! C2-W-117, C2-W-145: the marks of the spans that the repaired source holds or loses. A cell that takes in another one moves
//! the marks behind it below other cells, whose own content still reads back.

use super::cell_forms::{NodeLoss, list_of, same_cell};
use super::form_tables::{FormRow, FormTable, cells_of};
use super::span_rows::{Columns, ROWSPAN, Slot, mark_of, span_rows, widen};
use super::{Rows, TableRepair};
use crate::hash::{AddrMap, AddrSet};
use crate::view::V;
use crate::write::node::{id, trees_equal};
use std::collections::BTreeSet;

/// The marks of a cell in the order of the source: a cell of the tree, or `None` where the writer adds the mark.
#[derive(Default)]
struct Marks<'t> {
    below: Vec<Option<V<'t>>>,
    behind: Vec<Option<V<'t>>>,
}

/// The marks of each cell of `table` that has some.
fn marks_of<'t>(table: &FormTable<'t>) -> AddrMap<usize, Marks<'t>> {
    let mut marks: AddrMap<usize, Marks<'t>> = AddrMap::default();
    let mut above = Columns::new();
    for (span, row) in span_rows(table.table).iter().zip(&table.rows) {
        if span.starts_group {
            above.clear();
        }
        let mut columns = Columns::new();
        let mut last = None;
        for slot in &span.slots {
            let (own, added) = match slot {
                Slot::Cell(at) => (list_of(row.row, "children").get(*at), None),
                Slot::Mark(_, cell) => (None, Some(id(*cell))),
            };
            match mark_of(row.row, slot) {
                None => {
                    last = own.map(id);
                    columns.push(last);
                }
                Some(ROWSPAN) => {
                    let joined = added.or_else(|| above.get(columns.len()).copied().flatten());
                    if let Some(cell) = joined {
                        marks.entry(cell).or_default().below.push(own);
                    }
                    columns.push(joined);
                    last = None;
                }
                Some(_) => {
                    if let Some(cell) = added.or(last) {
                        marks.entry(cell).or_default().behind.push(own);
                    }
                    widen(&mut columns);
                }
            }
        }
        above = columns;
    }
    marks
}

/// Whether the source holds the fields of `cell` beside its content and its spans.
fn holds_fields(cell: V<'_>, back: V<'_>) -> bool {
    let mut fields = ["header", "align", "valign", "attrs"].iter();
    fields.all(|field| trees_equal(cell.at(field), back.at(field)))
}

/// What a source holds of the spans of a table.
#[derive(Default)]
struct SpanReads<'t> {
    /// The marks that it holds, and the cells whose spans are whole.
    held: Vec<usize>,
    /// The lost marks: the `span` of a mark of the tree, or the count of its cell.
    lost: Vec<(V<'t>, &'static str)>,
    /// The cells that lose nothing but marks.
    others_held: Vec<usize>,
}

impl<'t> SpanReads<'t> {
    fn of(table: &FormTable<'t>, now: &FormTable<'_>) -> Self {
        let mut reads = Self::default();
        let marks = marks_of(table);
        for (row, read) in table.rows.iter().zip(&now.rows) {
            let cells = cells_of(row.row).zip(cells_of(read.row));
            for ((cell, back), (own, read)) in cells.zip(row.cells.iter().zip(&read.cells)) {
                if let Some(marks) = marks.get(&id(cell))
                    && same_cell(own, read)
                {
                    reads.add(marks, cell, back);
                }
            }
        }
        reads
    }

    /// Adds the marks `marks` of `cell`, which reads as `back`.
    fn add(&mut self, marks: &Marks<'t>, cell: V<'t>, back: V<'_>) {
        let known = self.lost.len();
        let mut is_whole = true;
        for (marks, field) in [(&marks.behind, "colspan"), (&marks.below, ROWSPAN)] {
            let count = |cell: V<'_>| cell.at(field).as_u64().unwrap_or(1);
            let held = usize::try_from(count(back).saturating_sub(1)).unwrap_or(usize::MAX);
            is_whole &= held == marks.len() && count(cell) <= count(back);
            let (held, lost) = marks.split_at(held.min(marks.len()));
            self.held
                .extend(held.iter().flatten().map(|mark| id(*mark)));
            let lost = lost.iter();
            self.lost
                .extend(lost.map(|mark| mark.map_or((cell, field), |mark| (mark, "span"))));
        }
        if is_whole {
            self.held.push(id(cell));
        } else if self.lost.len() > known && holds_fields(cell, back) {
            self.others_held.push(id(cell));
        }
    }
}

impl<'t> TableRepair<'t> {
    /// Reports the marks of a span that the tables of the rows `failed` lose in the source, which reads as `now`, and takes
    /// back the reports of those that it holds. The loss of a mark that the writer adds is one of the count of its cell.
    pub(super) fn report_spans(
        &mut self,
        failed: &Rows<FormRow<'t>>,
        now: &[FormTable<'t>],
        settled: &mut AddrSet<usize>,
    ) {
        let mut lost = Vec::new();
        let tables: BTreeSet<_> = failed.keys().map(|(at, _)| *at).collect();
        for at in tables {
            let Some((table, now)) = self.wanted.get(at).zip(now.get(at)) else {
                continue;
            };
            let reads = SpanReads::of(table, now);
            settled.extend(&reads.held);
            self.held_spans.extend(reads.held);
            for cell in reads.others_held {
                // The reports of the marks replace the one of the cell.
                if self.named.whole.remove(&cell) {
                    settled.insert(cell);
                }
            }
            lost.extend(reads.lost);
        }
        let loose = std::mem::take(&mut self.loose).into_iter();
        let loose = loose.filter(|cell| !self.held_spans.contains(&id(*cell)));
        lost.extend(loose.map(|cell| (cell, ROWSPAN)));
        for (node, field) in lost {
            if !self.named.loses(node, "span") {
                self.lose(NodeLoss {
                    node,
                    field: Some(field),
                });
            }
        }
    }
}
