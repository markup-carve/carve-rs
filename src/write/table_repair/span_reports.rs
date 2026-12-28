//! C2-W-117, C2-W-145: the marks of the spans that the repaired source holds or loses. A cell that takes in another one moves
//! the marks behind it below other cells, whose own content still reads back.

use super::cell_forms::{Item, NodeLoss, list_of, same_cell};
use super::form_tables::{FormRow, FormTable, NewRow, is_mark, keys_of};
use super::span_rows::{Columns, ROWSPAN, Slot, SpanRow, mark_of, span_rows, widen};
use super::{Rows, TableRepair};
use crate::hash::{AddrMap, AddrSet};
use crate::view::V;
use crate::write::node::{id, trees_equal};
use std::collections::{BTreeSet, HashMap, HashSet};

/// The marks of a cell in the order of the source: a cell of the tree, or `None` where the writer adds the mark.
#[derive(Default)]
pub(super) struct Marks<'t> {
    below: Vec<Mark<'t>>,
    behind: Vec<Mark<'t>>,
}

pub(super) struct Mark<'t> {
    node: Option<V<'t>>,
    /// Its row and its slot there.
    place: (usize, usize),
}

impl Marks<'_> {
    /// Whether the cell `back` of a source has more rows or columns than these marks give.
    pub(super) fn are_fewer(&self, back: V<'_>) -> bool {
        let spans = [("colspan", &self.behind), (ROWSPAN, &self.below)];
        spans.iter().any(|(field, marks)| {
            let count = back.at(field).as_u64().unwrap_or(1);
            usize::try_from(count).unwrap_or(usize::MAX) > marks.len() + 1
        })
    }
}

impl<'t> Mark<'t> {
    /// The loss of the mark: its `span`, or the count `field` of its cell `cell` where the writer adds it.
    fn lost(&self, cell: V<'t>, field: &'static str) -> (V<'t>, &'static str) {
        self.node.map_or((cell, field), |node| (node, "span"))
    }
}

/// Whether the slot at `place` keeps its column, where `fixed` has the number of such slots of each row.
fn is_fixed(fixed: &[usize], (row, at): (usize, usize)) -> bool {
    fixed.get(row).is_some_and(|fixed| at < *fixed)
}

/// The marks of each cell of the rows `rows` with the slots `spans` that has some.
pub(super) fn marks_of<'t>(
    spans: &[&SpanRow<'t>],
    rows: &[FormRow<'t>],
) -> AddrMap<usize, Marks<'t>> {
    let mut marks: AddrMap<usize, Marks<'t>> = AddrMap::default();
    let mut above = Columns::new();
    for (index, (span, row)) in spans.iter().zip(rows).enumerate() {
        if span.starts_group {
            above.clear();
        }
        let mut columns = Columns::new();
        let mut last = None;
        for (at, slot) in span.slots.iter().enumerate() {
            let (own, added) = match slot {
                Slot::Cell(cell) => (list_of(row.row, "children").get(*cell), None),
                Slot::Mark(_, cell) => (None, Some(id(*cell))),
            };
            let mark = Mark {
                node: own,
                place: (index, at),
            };
            match mark_of(row.row, slot) {
                None => {
                    last = own.map(id);
                    columns.push(last);
                }
                Some(ROWSPAN) => {
                    let joined = added.or_else(|| above.get(columns.len()).copied().flatten());
                    if let Some(cell) = joined {
                        marks.entry(cell).or_default().below.push(mark);
                    }
                    columns.push(joined);
                    last = None;
                }
                Some(_) => {
                    if let Some(cell) = added.or(last) {
                        marks.entry(cell).or_default().behind.push(mark);
                    }
                    widen(&mut columns);
                }
            }
        }
        above = columns;
    }
    marks
}

/// The cells of a row that its source holds.
struct Aligned<'t, 'r> {
    /// A cell of the tree with its slot, and the cell with its content in the source.
    cells: Vec<(usize, V<'t>, V<'r>)>,
    /// The number of slots at the start of the row that keep their columns.
    fixed: usize,
    /// The cells behind the first one that takes in another, without those in `cells`: they are taken in or stand in
    /// another column. Where the first one takes in all that the source has less, one cell, the others have their cell of
    /// the source.
    moved: Vec<(V<'t>, Option<V<'r>>)>,
}

impl<'t, 'r> Aligned<'t, 'r> {
    /// The row `own`, written with the slots `slots`, whose source reads as `read`. Each cell stands at its slot, where a
    /// mark that joins nothing reads as a cell too. In a row with fewer cells than slots, some take in those behind them:
    /// the cells in front of the first of these keep their slots, and the others are found from the end of the row.
    fn of(own: &FormRow<'t>, slots: &[Slot<'t>], read: &FormRow<'r>) -> Self {
        let mut contents = own.cells.iter();
        let cells = list_of(own.row, "children");
        let slots = slots.iter().map(|slot| match slot {
            Slot::Cell(at) if mark_of(own.row, slot).is_none() => {
                cells.get(*at).zip(contents.next())
            }
            _ => None,
        });
        let slots: Vec<_> = slots.collect();
        let mut contents = read.cells.iter();
        let read = list_of(read.row, "children").iter();
        let read = read.map(|cell| (cell, (!is_mark(cell)).then(|| contents.next()).flatten()));
        let read: Vec<_> = read.collect();
        let is_whole = slots.len() == read.len();
        let mut aligned = Self {
            cells: Vec::new(),
            fixed: 0,
            moved: Vec::new(),
        };
        for (at, (slot, (back, items))) in slots.iter().zip(&read).enumerate() {
            if let Some((cell, own)) = slot {
                if items.is_some_and(|items| same_cell(own, items)) {
                    aligned.cells.push((at, *cell, *back));
                } else if !is_whole {
                    break;
                }
            }
            aligned.fixed += 1;
        }
        if !is_whole {
            aligned.add_end(&slots, &read);
        }
        aligned
    }

    /// Adds the cells behind the first one that takes in another.
    fn add_end(
        &mut self,
        slots: &[Option<(V<'t>, &Vec<Item<'t>>)>],
        read: &[(V<'r>, Option<&Vec<Item<'r>>>)],
    ) {
        let mut places: HashMap<String, Vec<usize>> = HashMap::new();
        for (at, slot) in slots.iter().enumerate().skip(self.fixed) {
            if let Some((_, own)) = slot {
                places.entry(keys_of(own)).or_default().push(at);
            }
        }
        let mut end = slots.len();
        for (at, (back, items)) in read.iter().enumerate().skip(self.fixed).rev() {
            let Some(places) = items.and_then(|items| places.get_mut(&keys_of(items))) else {
                continue;
            };
            while places.pop_if(|place| *place >= end).is_some() {}
            // Each cell in front of this one needs a slot of its own.
            if let Some(place) = places.pop_if(|place| *place >= at)
                && let Some(Some((cell, _))) = slots.get(place)
            {
                self.cells.push((place, *cell, *back));
                end = place;
            }
        }
        let known: HashSet<_> = self.cells.iter().map(|(at, ..)| *at).collect();
        let others = slots.iter().enumerate().skip(self.fixed + 1);
        let others = others.filter(|(at, _)| !known.contains(at));
        let joined = self.fixed + 1;
        let first = slots.get(self.fixed).and_then(Option::as_ref);
        let first = first.zip(read.get(self.fixed));
        let is_one_less = slots.len() == read.len() + 1
            && first.is_some_and(|((cell, _), (back, _))| !has_pipe(*cell) && has_pipe(*back));
        self.moved.extend(others.filter_map(|(at, slot)| {
            let place = at.checked_sub(1).filter(|_| is_one_less && at > joined);
            let back = place.and_then(|place| read.get(place)).map(|read| read.0);
            Some((slot.as_ref()?.0, back))
        }));
    }
}

impl<'t> FormTable<'t> {
    /// The slots of each row as the source has them: those of `first`, or the ones of the new row where `is_new` tells of
    /// one.
    pub(super) fn source_spans<'s>(
        &'s self,
        first: &'s [SpanRow<'t>],
        is_new: impl Fn(usize) -> bool,
    ) -> Vec<&'s SpanRow<'t>> {
        let spans = first.iter().enumerate();
        let spans = spans.map(|(at, span)| {
            let new = self.spans.get(at).filter(|_| is_new(at));
            new.unwrap_or(span)
        });
        spans.collect()
    }
}

/// Whether the source holds the fields of `cell` beside its content and its spans.
pub(super) fn holds_fields(cell: V<'_>, back: V<'_>) -> bool {
    lost_fields(cell, back).is_empty()
}

/// The fields of `cell` beside its content and its spans that `back` has otherwise.
pub(super) fn lost_fields(cell: V<'_>, back: V<'_>) -> Vec<&'static str> {
    let mut fields = vec!["header", "align", "valign", "attrs"];
    fields.retain(|field| !trees_equal(cell.at(field), back.at(field)));
    fields
}

/// Whether a string of `cell` has a pipe, as the source of a cell that takes in another one does.
fn has_pipe(cell: V<'_>) -> bool {
    if let Some(text) = cell.as_str() {
        return text.contains('|');
    }
    if let Some(items) = cell.as_array() {
        return items.iter().any(has_pipe);
    }
    let mut found = false;
    cell.each(&mut |_, field| found = found || has_pipe(field));
    found
}

/// Whether `cell` has a count `field` above one that `back` has too.
fn holds_count(cell: V<'_>, back: V<'_>, field: &str) -> bool {
    let count = cell.at(field).as_u64().filter(|count| *count > 1);
    count.is_some() && count == back.at(field).as_u64()
}

/// What a source holds of the spans of the repaired tables.
#[derive(Default)]
pub(super) struct SpanReads<'t> {
    /// The marks that it holds, and the cells whose spans are whole.
    held: Vec<usize>,
    /// The lost marks: the `span` of a mark of the tree, or the count of its cell.
    lost: Vec<(V<'t>, &'static str)>,
    /// The marks that it holds and the cells that lose nothing but marks, in rows where no cell takes in another one.
    settled: Vec<usize>,
}

impl<'t> SpanReads<'t> {
    /// Adds the rows of `table`, which its source reads as `now`. `is_new` tells whether the source has the new row at an
    /// index, whose marks can be moved.
    fn add_table(
        &mut self,
        table: &FormTable<'t>,
        now: &FormTable<'_>,
        is_new: impl Fn(usize) -> bool,
    ) {
        let first = span_rows(table.table);
        let spans = table.source_spans(&first, is_new);
        let marks = marks_of(&spans, &table.rows);
        let rows = table.rows.iter().zip(&now.rows).zip(&spans);
        let rows = rows.map(|((row, read), span)| Aligned::of(row, &span.slots, read));
        let rows: Vec<_> = rows.collect();
        let fixed: Vec<_> = rows.iter().map(|row| row.fixed).collect();
        for (at, (row, span)) in rows.iter().zip(&spans).enumerate() {
            let is_joined = row.fixed < span.slots.len();
            for (cell, back) in &row.moved {
                let has_count = back.is_some_and(|back| holds_count(*cell, back, ROWSPAN));
                if has_count {
                    self.held.push(id(*cell));
                }
                let marks = marks.get(&id(*cell)).into_iter();
                let marks = marks.flat_map(|marks| &marks.below);
                let marks = marks.filter(|mark| is_fixed(&fixed, mark.place));
                let marks = marks.filter(|mark| mark.node.is_some() || !has_count);
                let lost = marks.map(|mark| mark.lost(*cell, ROWSPAN));
                self.lost.extend(lost);
            }
            for (slot, cell, back) in &row.cells {
                if let Some(marks) = marks.get(&id(*cell)) {
                    let known = self.lost.len();
                    let is_whole = self.add_marks(marks, (at, *slot), (*cell, *back), &fixed);
                    if is_whole {
                        self.held.push(id(*cell));
                    } else if self.lost.len() > known && !is_joined && holds_fields(*cell, *back) {
                        self.settled.push(id(*cell));
                    }
                }
            }
        }
    }

    /// Adds the marks `marks` of the cell at `place`, which reads as the other one of `cells`, and gives back whether the
    /// source holds them all. A mark stands below its own cell where both keep their columns.
    fn add_marks(
        &mut self,
        marks: &Marks<'t>,
        place: (usize, usize),
        (cell, back): (V<'t>, V<'_>),
        fixed: &[usize],
    ) -> bool {
        let mut is_whole = true;
        for (marks, field) in [(&marks.behind, "colspan"), (&marks.below, ROWSPAN)] {
            let count = |cell: V<'_>| cell.at(field).as_u64().unwrap_or(1);
            let held = usize::try_from(count(back).saturating_sub(1)).unwrap_or(usize::MAX);
            is_whole &= held == marks.len() && count(cell) <= count(back);
            let (held, lost) = marks.split_at(held.min(marks.len()));
            for mark in held {
                if field == ROWSPAN && !(is_fixed(fixed, place) && is_fixed(fixed, mark.place)) {
                    is_whole = false;
                } else if let Some(node) = mark.node {
                    self.held.push(id(node));
                    if is_fixed(fixed, mark.place) {
                        self.settled.push(id(node));
                    }
                }
            }
            self.lost
                .extend(lost.iter().map(|mark| mark.lost(cell, field)));
        }
        is_whole
    }
}

impl<'t> TableRepair<'t> {
    /// What the source, which has the new rows `kept` and reads as `now`, holds of the spans in the tables of the rows
    /// `failed`.
    pub(super) fn span_reads(
        &self,
        failed: &Rows<FormRow<'t>>,
        kept: &Rows<NewRow<'t>>,
        now: &[FormTable<'t>],
    ) -> SpanReads<'t> {
        let mut reads = SpanReads::default();
        let tables: BTreeSet<_> = failed.keys().map(|(at, _)| *at).collect();
        for at in tables {
            if let Some((table, now)) = self.wanted.get(at).zip(now.get(at)) {
                reads.add_table(table, now, |row| kept.contains_key(&(at, row)));
            }
        }
        reads
    }

    /// Reports the lost marks of `reads`, and takes back the reports of those that the source holds. The loss of a mark that
    /// the writer adds is one of the count of its cell.
    pub(super) fn report_spans(&mut self, reads: SpanReads<'t>, settled: &mut AddrSet<usize>) {
        self.held_spans.extend(reads.held);
        for node in reads.settled {
            // The reports of its marks replace the one of a cell.
            self.named.whole.remove(&node);
            settled.insert(node);
        }
        let loose = std::mem::take(&mut self.loose).into_iter();
        let loose = loose.filter(|cell| !self.held_spans.contains(&id(*cell)));
        let loose: Vec<_> = loose.map(|cell| (cell, ROWSPAN)).collect();
        for (node, field) in reads.lost.into_iter().chain(loose) {
            if !self.named.loses(node, "span") {
                self.lose(NodeLoss {
                    node,
                    field: Some(field),
                });
            }
        }
    }
}
