//! C2-W-117: the reports of the column spans of a finished write. An escape can give a row back one joined cell and join
//! others, so the marks of a row are compared with its final source.

use super::cell_forms::{NodeLoss, list_of};
use super::form_tables::{is_mark, rows_in};
use super::reports::entry_of;
use crate::ast::NodeKind;
use crate::view::V;
use crate::write::independent_losses::ancestors;
use crate::write::node::{
    for_each_slot, is_inline_parent, kind, result_fields, s, skipped_in, trees_equal,
};
use crate::write::spans::{RowSlot, table_slots};
use crate::write::stray_code::Written;
use crate::write::{CodeReadback, Settings, in_document_order};
use std::collections::HashSet;

const COLSPAN: &str = "colspan";

/// What stands between two pipes of a row.
#[derive(Clone, Copy)]
enum Slot {
    /// The `<` of a column span.
    Mark,
    /// Anything else, with the number of `<` that its content holds as text.
    Content(usize),
}

impl Slot {
    fn of(cell: V<'_>) -> Self {
        match s(cell, "span") {
            Some(COLSPAN) => Self::Mark,
            Some(_) => Self::Content(0),
            None => Self::Content(marks_in(cell)),
        }
    }

    const fn is_mark(self) -> bool {
        matches!(self, Self::Mark)
    }

    const fn content(self) -> usize {
        match self {
            Self::Mark => 0,
            Self::Content(count) => count,
        }
    }
}

/// The number of `<` in the strings of `value` that stand as a joined cell holds a mark.
fn marks_in(value: V<'_>) -> usize {
    if let Some(text) = value.as_str() {
        return lone_marks(text);
    }
    if let Some(items) = value.as_array() {
        return items.iter().map(marks_in).sum();
    }
    if !value.is_object() {
        return 0;
    }
    let results = value.get("type").and_then(|_| result_fields(value));
    let mut count = 0;
    value.each(&mut |name, field| {
        if !skipped_in(value, results, name, false) {
            count += marks_in(field);
        }
    });
    count
}

/// The number of `<` that stand alone between the pipes and the ends of `text`. A head row has `|= <`.
fn lone_marks(text: &str) -> usize {
    if !text.contains('<') {
        return 0;
    }
    let mut parts = text.split('|').peekable();
    let mut count = 0;
    while let Some(part) = parts.next() {
        // The backslash of an escaped pipe.
        let escape = part.strip_suffix('\\').filter(|_| parts.peek().is_some());
        let part = escape.unwrap_or(part);
        let part = part.strip_prefix('=').unwrap_or(part);
        let part = part.trim_matches([' ', '\t']);
        count += usize::from(matches!(part, "<" | "\\<"));
    }
    count
}

/// Whether each slot of the written row `slots` is a `<` mark that its source `read` has as a mark too. A cell that joins
/// others holds their marks in its content, so the source has each mark of the row in either form and in the same order.
/// The content of a cell can lose marks in the source, so a mark can have more than one place there. It stands where all
/// of them do.
fn standing_marks(slots: &[Slot], read: &[Slot]) -> Vec<bool> {
    // How many marks stand in front of each `<` of the source.
    let mut stand_before = vec![0];
    let mut standing = 0;
    for slot in read {
        if slot.is_mark() {
            standing += 1;
            stand_before.push(standing);
        }
        stand_before.extend(std::iter::repeat_n(standing, slot.content()));
    }
    let count = |at: usize| stand_before.get(at).copied().unwrap_or(0);
    let mut marks_left = slots.iter().filter(|slot| slot.is_mark()).count();
    let mut content_left: usize = slots.iter().map(|slot| slot.content()).sum();
    let (mut marks, mut content) = (0, 0);
    let mut stands = |(at, slot): (usize, &Slot)| {
        content += slot.content();
        content_left -= slot.content();
        if !slot.is_mark() {
            return false;
        }
        marks_left -= 1;
        let limit = (stand_before.len() - 1).saturating_sub(marks_left);
        let from = marks.max(limit.saturating_sub(1 + content_left));
        marks += 1;
        let end = limit.min(marks + content);
        if from >= end {
            // A row that the writer gave copies of its marks has more than its cells can give. There the place counts.
            return slots.len() == read.len() && read.get(at).is_some_and(|slot| slot.is_mark());
        }
        count(end) - count(from) == end - from
    };
    slots.iter().enumerate().map(&mut stands).collect()
}

/// The inlines of the only paragraph of `cell`, which a source has as a cell paragraph; its blocks otherwise.
fn content_of(cell: V<'_>) -> V<'_> {
    let block = list_of(cell, "children").single();
    let is_line =
        |block: &V<'_>| matches!(kind(*block), NodeKind::CellParagraph | NodeKind::Paragraph);
    let line = block.filter(is_line);
    line.unwrap_or(cell).at("children")
}

/// Whether the cell `read` of a source is the written slot `form` of the cell `own`, or of an added mark.
fn is_held(form: Slot, own: Option<V<'_>>, read: V<'_>) -> bool {
    if form.is_mark() {
        return Slot::of(read).is_mark();
    }
    let is_same = |own: V<'_>| {
        trees_equal(own.at("span"), read.at("span"))
            && trees_equal(content_of(own), content_of(read))
    };
    own.is_some_and(is_same)
}

/// A mark of a column span in a written row.
struct ColumnMark {
    slot: usize,
    /// The index of the cell that it belongs to.
    cell: usize,
    /// Its own index, or `None` where the writer adds it for a count.
    own: Option<usize>,
}

/// A row of the tree as it is written.
struct WrittenRow<'t> {
    slots: Vec<Slot>,
    /// The cell of each slot, or `None` for an added mark.
    cells: Vec<Option<V<'t>>>,
    marks: Vec<ColumnMark>,
    /// The cells, in order, whose count is above the limit of a write, which loses it also where every mark stands.
    limited: Vec<usize>,
}

impl<'t> WrittenRow<'t> {
    fn of(row: V<'t>, slots: &[RowSlot]) -> Self {
        let cells = list_of(row, "children");
        let mut written = Self {
            slots: Vec::new(),
            cells: Vec::new(),
            marks: Vec::new(),
            limited: Vec::new(),
        };
        // The cell in front of the next slot, with the marks between them.
        let mut last = None;
        for (slot, given) in slots.iter().enumerate() {
            let (own, form) = match given {
                RowSlot::Cell(at) | RowSlot::Limited(at) => {
                    (Some(*at), cells.get(*at).map(Slot::of))
                }
                RowSlot::Mark(COLSPAN, _) => (None, Some(Slot::Mark)),
                RowSlot::Mark(..) => (None, None),
            };
            if let RowSlot::Limited(at) = given {
                written.limited.push(*at);
            }
            let form = form.unwrap_or(Slot::Content(0));
            if form.is_mark() {
                let mark = last.map(|cell| ColumnMark { slot, cell, own });
                written.marks.extend(mark);
            } else {
                last = own.filter(|at| cells.get(*at).is_some_and(|cell| !is_mark(cell)));
            }
            written.slots.push(form);
            written.cells.push(own.and_then(|at| cells.get(at)));
        }
        written
    }

    /// Whether each slot is a mark that the source, which reads as the cells `read`, has too. The cells at both ends of the
    /// row that read back tell their marks; those between them are matched by their order.
    fn standing(&self, read: &[V<'_>]) -> Vec<bool> {
        let own = self.slots.iter().zip(&self.cells);
        let is_held = |((form, own), read): &((&Slot, &Option<V<'_>>), &V<'_>)| {
            is_held(**form, **own, **read)
        };
        let first = own.clone().zip(read).take_while(is_held).count();
        let rest = self.slots.len().min(read.len()) - first;
        let ends = own.rev().zip(read.iter().rev()).take(rest);
        let last = ends.take_while(is_held).count();
        let between = |len: usize| first..len - last;
        let read: Vec<_> = read.iter().map(|cell| Slot::of(*cell)).collect();
        let mut standing: Vec<_> = self.slots.iter().map(|slot| slot.is_mark()).collect();
        if let Some(slots) = self.slots.get(between(self.slots.len()))
            && let Some(read) = read.get(between(read.len()))
            && let Some(open) = standing.get_mut(between(self.slots.len()))
        {
            open.copy_from_slice(&standing_marks(slots, read));
        }
        standing
    }
}

/// A row of the tree with a column span.
struct SpanRow<'t> {
    /// Its place among the rows of all tables.
    index: usize,
    row: V<'t>,
    path: String,
    written: WrittenRow<'t>,
}

/// The tables of `doc` in document order, with their paths. The source holds none that stands in a cell or in an include.
fn tables_of(doc: V<'_>) -> Vec<(V<'_>, String)> {
    let mut found = Vec::new();
    let mut pending = vec![(doc, String::new())];
    while let Some((node, path)) = pending.pop() {
        if kind(node) == NodeKind::Table {
            found.push((node, path));
        } else if kind(node) != NodeKind::Include && !is_inline_parent(node) {
            let first = pending.len();
            for_each_slot(node, false, &mut |nodes, step, single| {
                pending.extend(nodes.iter().enumerate().map(|(at, node)| {
                    let path = if single {
                        format!("{path}/{step}")
                    } else {
                        format!("{path}/{step}/{at}")
                    };
                    (node, path)
                }));
            });
            if let Some(added) = pending.get_mut(first..) {
                added.reverse();
            }
        }
    }
    found
}

fn is_wide(cell: V<'_>) -> bool {
    cell.get(COLSPAN).is_some_and(|count| !count.is_null()) || s(cell, "span") == Some(COLSPAN)
}

/// The rows of `tables` with a column span, and the number of all their rows.
fn span_rows<'t>(tables: &[(V<'t>, String)]) -> (Vec<SpanRow<'t>>, usize) {
    let mut rows = Vec::new();
    let mut count = 0;
    for (table, path) in tables {
        let own: Vec<_> = rows_in(*table).collect();
        let first = count;
        count += own.len();
        let mut cells = own.iter().flat_map(|row| list_of(*row, "children"));
        if !cells.any(is_wide) {
            continue;
        }
        let placed = own.iter().zip(table_slots(*table).0).enumerate();
        rows.extend(placed.filter_map(|(at, (row, (group, place, slots)))| {
            let written = WrittenRow::of(*row, &slots);
            (!written.marks.is_empty()).then(|| SpanRow {
                index: first + at,
                row: *row,
                path: format!("{path}/children/{group}/children/{place}"),
                written,
            })
        }));
    }
    (rows, count)
}

/// What the final source changes in the reports of a write.
struct Changes<'t, 'k> {
    /// The paths of the reports of the write.
    known: HashSet<&'k str>,
    /// Those that do not hold.
    dropped: HashSet<String>,
    /// The lost spans: a mark, or a cell whose count gives it, with the path of either.
    lost: Vec<(NodeLoss<'t>, String)>,
}

impl<'t> Changes<'t, '_> {
    /// Compares the column spans of `row` with its source, which reads as `read`.
    fn compare(&mut self, row: &SpanRow<'t>, read: V<'_>) {
        let read: Vec<_> = list_of(read, "children").iter().collect();
        let standing = row.written.standing(&read);
        let mut above = std::iter::once(&*row.path).chain(ancestors(&row.path));
        let is_covered = above.any(|path| !path.is_empty() && self.known.contains(path));
        for marks in row.written.marks.chunk_by(|a, b| a.cell == b.cell) {
            let stands = |mark: &&ColumnMark| standing.get(mark.slot) == Some(&true);
            let (held, lost): (Vec<_>, Vec<_>) = marks.iter().partition(stands);
            for mark in held {
                if let Some(own) = mark.own {
                    self.drop_report(row, own, "span");
                }
            }
            match marks.first() {
                Some(mark) if lost.is_empty() => {
                    if row.written.limited.binary_search(&mark.cell).is_err() {
                        self.drop_report(row, mark.cell, COLSPAN);
                    }
                }
                _ if !is_covered => self.report(row, &lost),
                _ => {}
            }
        }
    }

    fn drop_report(&mut self, row: &SpanRow<'_>, cell: usize, field: &str) {
        self.dropped
            .insert(format!("{}/children/{cell}/{field}", row.path));
    }

    /// Reports the marks `lost` of one cell of `row`, once for those that its count gives. The report of a whole cell or
    /// mark counts for its span, but not that of a cell whose blocks are written as text.
    fn report(&mut self, row: &SpanRow<'t>, lost: &[&ColumnMark]) {
        let Some(first) = lost.first() else {
            return;
        };
        let cells = list_of(row.row, "children");
        let is_whole = cells.get(first.cell).is_some_and(|cell| {
            let block = list_of(cell, "children").single();
            block.is_some_and(|block| kind(block) == NodeKind::CellParagraph)
        });
        let cell = format!("{}/children/{}", row.path, first.cell);
        let is_cell_known = is_whole && self.known.contains(cell.as_str());
        let mut is_count_lost = false;
        for mark in lost {
            if mark.own.is_none() {
                if is_count_lost {
                    continue;
                }
                is_count_lost = true;
            }
            let (place, field) = mark.own.map_or((mark.cell, COLSPAN), |own| (own, "span"));
            if is_cell_known {
                // The count of a wider cell than any source has is a loss of its own.
                if mark.own.is_some() || row.written.limited.binary_search(&mark.cell).is_err() {
                    self.drop_report(row, place, field);
                }
                continue;
            }
            let path = format!("{}/children/{place}", row.path);
            let is_known = self.known.contains(format!("{path}/{field}").as_str())
                || (mark.own.is_some() && self.known.contains(path.as_str()));
            if let Some(node) = cells.get(place).filter(|_| !is_known) {
                let field = Some(field);
                self.lost.push((NodeLoss { node, field }, path));
            }
        }
    }
}

/// `written`, the final write of `doc`, with a report of each column span that its source lost, and without those of the
/// ones that stand.
pub(in crate::write) fn with_column_spans(
    doc: V<'_>,
    settings: &Settings,
    (source, mut entries): Written,
) -> Written {
    let (rows, count) = span_rows(&tables_of(doc));
    if rows.is_empty() {
        return (source, entries);
    }
    let mut changes = Changes {
        known: entries.iter().filter_map(|e| e.path.as_deref()).collect(),
        dropped: HashSet::new(),
        lost: Vec::new(),
    };
    let scope = settings.scope.clone().unwrap_or_default();
    let readback = CodeReadback::new(scope, settings.extensions.clone());
    readback.inspect_typed(&source, |read| {
        let tables = tables_of(read).into_iter();
        let read: Vec<_> = tables.flat_map(|(table, _)| rows_in(table)).collect();
        // A loss can split a table or join two; then no row of the source is known to be one of the tree.
        for row in rows.iter().filter(|_| read.len() == count) {
            if let Some(read) = read.get(row.index) {
                changes.compare(row, *read);
            }
        }
    });
    let Changes { dropped, lost, .. } = changes;
    entries.retain(|entry| {
        let path = entry.path.as_ref();
        path.is_none_or(|path| !dropped.contains(path))
    });
    if !lost.is_empty() {
        entries.extend(lost.iter().map(|(loss, path)| entry_of(loss, path)));
        entries = in_document_order(doc, entries);
    }
    (source, entries)
}

#[cfg(test)]
#[path = "../tests/column_marks_test.rs"]
mod column_marks_test;
