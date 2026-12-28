//! C2-W-088: the rows of a table with spans, each written without the other rows that its spans reach into (carve#8863).

use super::cell_forms::{Item, NodeLoss, list_of, same_cell};
use super::form_tables::{FormRow, FormTable, NewRow, is_mark, keys_of};
use super::reports::frame;
use super::{CellSource, Rows, TableRepair};
use crate::ast::NodeKind;
use crate::view::V;
use crate::write::Pool;
use crate::write::facts::Entry;
use crate::write::node::{flag, id, kind, s};
use crate::write::spans::{RowSlot, table_slots};
use crate::write::trim::moved_layout;
use serde_json::json;
use std::collections::{BTreeSet, HashMap};

const ROWSPAN: &str = "rowspan";

/// What stands between two pipes of a row: its cell at an index, or a mark that only the source has, with the cell that it
/// belongs to.
#[derive(Clone, Copy)]
pub(super) enum Slot<'t> {
    Cell(usize),
    Mark(&'static str, V<'t>),
}

/// The slots of a row.
pub(super) struct SpanRow<'t> {
    slots: Vec<Slot<'t>>,
    /// No mark of the row joins a cell of the row above.
    starts_group: bool,
}

/// A row on its own, with the row of empty cells above it that a `^` joins.
pub(super) struct Alone<'t, 's> {
    pub(super) rows: Vec<V<'t>>,
    slots: Option<&'s [Slot<'t>]>,
}

fn has_span(cell: V<'_>) -> bool {
    ["span", "colspan", ROWSPAN]
        .iter()
        .any(|field| cell.get(field).is_some())
}

/// The span that the slot of `row` marks.
fn mark_of<'t>(row: V<'t>, slot: &Slot<'_>) -> Option<&'t str> {
    match slot {
        Slot::Mark(span, _) => Some(span),
        Slot::Cell(at) => {
            let cell = list_of(row, "children").get(*at);
            cell.filter(|cell| is_mark(*cell))
                .and_then(|cell| s(cell, "span"))
        }
    }
}

/// The cell of the tree that a `^` below each column of a row joins; none below a cell of more than one column.
type Columns = Vec<Option<usize>>;

/// A row whose added `^` marks stand below the cells that they belong to.
struct Placed<'t> {
    slots: Vec<Slot<'t>>,
    /// The place that each slot had before.
    from: Vec<usize>,
    columns: Columns,
    /// The marks that have no place yet.
    open: Vec<(usize, Slot<'t>, usize)>,
}

impl<'t> Placed<'t> {
    /// `row` with the slots `slots` below the columns `above`; `None` where a mark of the tree joins nothing, which reads as
    /// a text.
    fn of(row: V<'t>, slots: &[Slot<'t>], above: &[Option<usize>]) -> Option<Self> {
        let mut placed = Self {
            slots: Vec::new(),
            from: Vec::new(),
            columns: Vec::new(),
            open: Vec::new(),
        };
        let mut others = Vec::new();
        for (at, slot) in slots.iter().enumerate() {
            match slot {
                Slot::Mark(ROWSPAN, cell) => placed.open.push((at, *slot, id(*cell))),
                _ => others.push((at, *slot)),
            }
        }
        for (at, slot) in others {
            let mark = mark_of(row, &slot);
            if matches!(mark, None | Some(ROWSPAN)) {
                placed.take_marks(above);
            }
            placed.slots.push(slot);
            placed.from.push(at);
            match mark {
                Some(ROWSPAN) => {
                    let joined = above.get(placed.columns.len()).copied().flatten()?;
                    placed.columns.push(Some(joined));
                }
                Some(_) => widen(&mut placed.columns),
                None => placed.columns.push(cell_id(row, &slot)),
            }
        }
        placed.take_marks(above);
        Some(placed)
    }

    /// Adds the marks that belong to the cells above the next columns.
    fn take_marks(&mut self, above: &[Option<usize>]) {
        while let Some(Some(cell)) = above.get(self.columns.len())
            && let Some(next) = self.open.iter().position(|(_, _, own)| own == cell)
        {
            let (at, slot, own) = self.open.remove(next);
            self.slots.push(slot);
            self.from.push(at);
            self.columns.push(Some(own));
        }
    }

    fn is_moved(&self) -> bool {
        !self.open.is_empty() || !self.from.is_sorted()
    }

    fn lost_cells(&self) -> impl Iterator<Item = V<'t>> {
        self.open.iter().filter_map(|(_, slot, _)| match slot {
            Slot::Mark(_, cell) => Some(*cell),
            Slot::Cell(_) => None,
        })
    }
}

/// Adds a column to the last cell of `columns`.
fn widen(columns: &mut Columns) {
    if let Some(cell) = columns.last_mut() {
        *cell = None;
    }
    columns.push(None);
}

fn cell_id(row: V<'_>, slot: &Slot<'_>) -> Option<usize> {
    match slot {
        Slot::Cell(at) => list_of(row, "children").get(*at).map(id),
        Slot::Mark(_, cell) => Some(id(*cell)),
    }
}

/// The columns of the row `own` with the slots `slots`, which its source reads as `read`. Behind a cell that takes in
/// another one, they are not known.
fn read_columns(
    own: &FormRow<'_>,
    slots: &[Slot<'_>],
    read: &FormRow<'_>,
    above: &[Option<usize>],
) -> Columns {
    let mut columns = Vec::new();
    let mut cells = own.cells.iter().zip(&read.cells);
    let children = list_of(read.row, "children");
    for slot in slots {
        match mark_of(own.row, slot) {
            Some(ROWSPAN) => {
                // The row above may be a new one, so the first source does not tell what its mark joins now.
                let joined = above.get(columns.len()).copied().flatten();
                let belongs = |cell: &usize| match slot {
                    Slot::Mark(_, own) => id(*own) == *cell,
                    Slot::Cell(_) => true,
                };
                columns.push(joined.filter(belongs));
            }
            Some(_) => widen(&mut columns),
            None => {
                columns.push(cell_id(own.row, slot));
                let is_same = cells.next().is_some_and(|(own, read)| same_cell(own, read));
                if !is_same && children.len() != slots.len() {
                    break;
                }
            }
        }
    }
    columns
}

fn is_header(row: V<'_>) -> bool {
    let mut cells = list_of(row, "children").iter();
    cells.all(|cell| is_mark(cell) || flag(cell, "header"))
}

/// The slots of each row of `table`; empty for a table without spans.
pub(super) fn span_rows(table: V<'_>) -> Vec<SpanRow<'_>> {
    let rows = list_of(table, "children").iter();
    let mut cells = rows
        .flat_map(|group| list_of(group, "children"))
        .flat_map(|row| list_of(row, "children"));
    if !cells.any(has_span) {
        return Vec::new();
    }
    let slot = |slot| match slot {
        RowSlot::Cell(at) | RowSlot::Limited(at) => Some(Slot::Cell(at)),
        RowSlot::Mark(span, at) => Some(Slot::Mark(span, table.lookup(&at)?)),
    };
    let mut last = None;
    let rows = table_slots(table).0.into_iter();
    rows.map(|(group, _, slots)| SpanRow {
        slots: slots.into_iter().filter_map(slot).collect(),
        starts_group: last.replace(group) != Some(group),
    })
    .collect()
}

fn empty_cell(pool: &Pool, header: bool) -> V<'_> {
    let content = json!([{"type": "cell_paragraph", "children": []}]);
    V::Json(pool.json(json!({"type": "table_cell", "header": header, "children": content})))
}

/// `node` with `children`, without its row span, whose other rows are not written.
fn alone_with<'t>(pool: &'t Pool, node: V<'t>, children: &[V<'t>]) -> V<'t> {
    let mut copy = json!({"children": []});
    if let Some(fields) = copy.as_object_mut() {
        node.each(&mut |name, value| {
            if name != "children" && name != ROWSPAN {
                fields.insert(name.into(), value.to_value());
            }
        });
    }
    frame(pool, V::Json(pool.json(copy)), children)
}

impl<'t> TableRepair<'t> {
    /// The rows of `rows` without fields that the sources `cells`, side by side, read as.
    pub(super) fn joined(
        &mut self,
        rows: &Rows<FormRow<'t>>,
        cells: &HashMap<String, CellSource<'t>>,
    ) -> Rows<NewRow<'t>> {
        let mut found = Rows::new();
        let mut lines = Vec::new();
        for (place, form) in rows {
            let line_of = |items: &[Item<'_>]| cells.get(&keys_of(items))?.line.as_deref();
            let table = self
                .wanted
                .get(place.0)
                .filter(|_| !self.settings.align_tables);
            if let Some(joined) = table.and_then(|t| t.joined_line(place.1, form, line_of)) {
                lines.push((place, form, joined));
            }
        }
        if lines.is_empty() {
            return found;
        }
        let mut source = String::new();
        for (_, _, (above, line)) in &lines {
            source.push_str(above);
            source.push_str(line);
            source.push_str("\n\n");
        }
        if !self.definitions.is_empty() {
            source.push_str(&self.alone(&[], Vec::new()));
        }
        let read = self.tables_of(&source).unwrap_or_default();
        if read.len() < lines.len() {
            return found;
        }
        for ((place, form, (above, line)), table) in lines.into_iter().zip(read) {
            if table.rows.len() == 1 + usize::from(!above.is_empty())
                && let Some(row) = table.rows.last()
                && let Some(form) = form.as_read(row)
            {
                let (lines, is_short) = (vec![line], row.cells.len() < form.cells.len());
                found.insert(
                    *place,
                    NewRow {
                        form,
                        lines,
                        is_short,
                    },
                );
            }
        }
        found
    }

    /// Takes the new rows with an added `^` that does not stand below its cell out of `rows`, and gives back those to write
    /// again with their marks in place. A wider cell can end a span, and a loss can take in or move the cells above.
    /// `read` is what the source reads as.
    pub(super) fn take_loose(
        &mut self,
        rows: &mut Rows<NewRow<'t>>,
        read: &[FormTable<'t>],
    ) -> Rows<FormRow<'t>> {
        let mut open = Rows::new();
        let mut lost = Vec::new();
        let changed: BTreeSet<_> = rows.keys().map(|(at, _)| *at).collect();
        for at in changed {
            let Some((table, read)) = self.wanted.get_mut(at).zip(read.get(at)) else {
                continue;
            };
            let mut above = Columns::new();
            let spans = table.spans.iter_mut().zip(&table.rows).zip(&read.rows);
            for (index, ((span, own), old)) in spans.enumerate() {
                if span.starts_group {
                    above.clear();
                }
                let place = (at, index);
                // A row that keeps its cells has marks to move too, where those of a row above move.
                let is_whole = rows.contains_key(&place) || own.is_held_by(old);
                let placed = Placed::of(own.row, &span.slots, &above).filter(|_| is_whole);
                let Some(placed) = placed else {
                    rows.remove(&place);
                    let is_head = index == 0 && is_header(old.row) && !is_header(own.row);
                    above = read_columns(own, &span.slots, old, &above);
                    // A first row with only header cells left is a head, whose cells reach into no body.
                    above.retain(|_| !is_head);
                    continue;
                };
                if placed.is_moved() {
                    rows.remove(&place);
                    open.insert(place, own.clone());
                    lost.extend(placed.lost_cells());
                }
                span.slots = placed.slots;
                above = placed.columns;
            }
        }
        for node in lost {
            if !self.named.loses(node, "span") {
                self.lose(NodeLoss {
                    node,
                    field: Some(ROWSPAN),
                });
            }
        }
        open
    }
}

impl<'t> FormTable<'t> {
    /// `row`, the row `index` with its new content, in a group of the kind of `group`.
    pub(super) fn alone(
        &self,
        pool: &'t Pool,
        group: V<'_>,
        index: usize,
        row: V<'t>,
    ) -> Alone<'t, '_> {
        let Some(SpanRow { slots, .. }) = self.spans.get(index) else {
            return Alone {
                rows: vec![row],
                slots: None,
            };
        };
        let own = list_of(row, "children");
        let cells = slots.iter().map(|slot| match slot {
            Slot::Cell(at) => own.get(*at).map_or_else(
                || empty_cell(pool, false),
                |cell| {
                    let children: Vec<_> = list_of(cell, "children").iter().collect();
                    alone_with(pool, cell, &children)
                },
            ),
            Slot::Mark(span, _) => V::Json(pool.json(
                json!({"type": "table_cell", "header": false, "span": span, "children": []}),
            )),
        });
        let cells: Vec<_> = cells.collect();
        let mut rows = Vec::new();
        if slots.iter().any(|slot| mark_of(row, slot) == Some(ROWSPAN)) {
            let is_head = kind(group) == NodeKind::TableHead;
            let empty = vec![empty_cell(pool, is_head); cells.len()];
            let above = json!({"type": "table_row", "children": []});
            rows.push(frame(pool, V::Json(pool.json(above)), &empty));
        }
        rows.push(alone_with(pool, row, &cells));
        Alone {
            rows,
            slots: Some(slots),
        }
    }

    /// The line of the row `index` with the sources that `line_of` gives for its cells, below the line that its marks
    /// need; `None` for a row with more than cells and marks.
    pub(super) fn joined_line<'s>(
        &self,
        index: usize,
        form: &FormRow<'_>,
        line_of: impl Fn(&[Item<'_>]) -> Option<&'s str>,
    ) -> Option<(String, String)> {
        if !form.is_bare() {
            return None;
        }
        let mut cells = form.cells.iter().map(|items| line_of(items));
        let Some(SpanRow { slots, .. }) = self.spans.get(index) else {
            let sources = cells.collect::<Option<Vec<_>>>()?;
            return Some((String::new(), line(&sources)));
        };
        let mut sources = Vec::new();
        let mut above = String::new();
        for slot in slots {
            sources.push(match mark_of(form.row, slot) {
                Some(ROWSPAN) => "^",
                Some(_) => "<",
                None => cells.next()??,
            });
        }
        if sources.contains(&"^") {
            above = line(&vec!["x"; sources.len()]) + "\n";
        }
        Some((above, line(&sources)))
    }
}

fn line(sources: &[&str]) -> String {
    format!("| {} |", sources.join(" | "))
}

impl Alone<'_, '_> {
    /// `layout`, with paths below the row in its table, at the cells that its marks move.
    pub(super) fn layout(&self, layout: Vec<Entry>, place: &str) -> Vec<Entry> {
        let Some(slots) = self.slots else {
            return layout;
        };
        if slots.iter().all(|slot| matches!(slot, Slot::Cell(_))) {
            return layout;
        }
        moved_layout(&layout, |path| {
            let Some(below) = path.strip_prefix(place)?.strip_prefix("/children/") else {
                return Some(path.to_string());
            };
            let (cell, tail) = below.split_at(below.find('/').unwrap_or(below.len()));
            let cell = cell.parse::<usize>().ok()?;
            let is_own = |slot: &Slot<'_>| matches!(slot, Slot::Cell(at) if *at == cell);
            let to = slots.iter().position(is_own)?;
            Some(format!("{place}/children/{to}{tail}"))
        })
    }
}
