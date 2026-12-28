//! C2-W-124: the losses of the rows that a source does not hold. Where it joins cells of a row, those behind the joined
//! ones stand at another place, so the pipes in a joined cell tell the place of each cell.

use super::cell_forms::{Item, NodeLoss, list_of, same_cell};
use super::form_tables::{
    FormRow, FormTable, NewRow, cells_of, is_mark, loses_field, missing_content,
};
use super::span_reports::{Marks, marks_of};
use super::span_rows::{Slot, mark_of, span_rows};
use super::written::{placed_nodes, written_nodes};
use super::{Rows, TableRepair};
use crate::ast::NodeKind;
use crate::hash::{AddrMap, AddrSet};
use crate::view::V;
use crate::write::node::{id, kind, trees_equal};
use std::collections::{BTreeSet, HashSet};

/// Where the source holds a cell of the tree, as an index among the cells of its row there.
#[derive(Clone, Copy)]
pub(super) enum Place {
    Alone(usize),
    /// In front of the cells that it takes in.
    Joined(usize),
    /// As [`Self::Alone`], with rows or columns that the tree does not give the cell.
    Grown,
    /// In the content of another cell.
    Taken,
}

/// The number of pipes in the strings of `value`.
fn pipes_in(value: V<'_>) -> usize {
    if let Some(text) = value.as_str() {
        return text.matches('|').count();
    }
    if let Some(items) = value.as_array() {
        return items.iter().map(pipes_in).sum();
    }
    let mut count = 0;
    if value.is_object() {
        value.each(&mut |_, field| count += pipes_in(field));
    }
    count
}

/// The pipes in each cell of `row`, in the form that a source can hold, or `None` for a mark.
fn pipes_of(row: &FormRow<'_>) -> Vec<Option<usize>> {
    let mut contents = row.cells.iter();
    let cells = list_of(row.row, "children").iter().map(|cell| {
        let items = (!is_mark(cell)).then(|| contents.next())??;
        Some(items.iter().map(|item| pipes_in(item.node)).sum())
    });
    cells.collect()
}

/// As [`pipes_of`], for the row `own` as it is written with the slots `slots`.
fn written_pipes(own: &FormRow<'_>, slots: Option<&[Slot<'_>]>) -> Vec<Option<usize>> {
    let cells = pipes_of(own);
    let Some(slots) = slots else {
        return cells;
    };
    let slots = slots.iter().map(|slot| match slot {
        Slot::Cell(at) if mark_of(own.row, slot).is_none() => cells.get(*at).copied().flatten(),
        _ => None,
    });
    slots.collect()
}

/// The places of the cells of the row `own`, written with the slots `slots`, in its source `read`. `None` where the source
/// joins no cells, or where the pipes do not add up, as beside a cell that lost a pipe of its own.
fn places_of(
    own: &FormRow<'_>,
    slots: Option<&[Slot<'_>]>,
    read: &FormRow<'_>,
) -> Option<Vec<Place>> {
    let own = written_pipes(own, slots);
    let read = pipes_of(read);
    // A mark that joins nothing reads as a text, which is a cell more.
    let has_more = read.iter().flatten().count() > own.iter().flatten().count();
    if read.len() > own.len() || (read.len() == own.len() && !has_more) {
        return None;
    }
    let mut own = own.into_iter();
    let mut places = Vec::new();
    let mut contents = 0;
    for back in read {
        let first = own.next()?;
        let mut pipes = back.unwrap_or(0).checked_sub(first.unwrap_or(0))?;
        let mut taken = 0;
        while pipes > 0 {
            let next = own.next()?;
            pipes = pipes.checked_sub(1 + next.unwrap_or(0))?;
            taken += usize::from(next.is_some());
        }
        if first.is_some() {
            back?;
            places.push(if taken > 0 {
                Place::Joined(contents)
            } else {
                Place::Alone(contents)
            });
        }
        places.extend(std::iter::repeat_n(Place::Taken, taken));
        contents += usize::from(back.is_some());
    }
    own.next().is_none().then_some(places)
}

impl<'t> TableRepair<'t> {
    /// The places of the cells of those rows of `failed` whose source, which has the new rows `kept` and reads as `now`,
    /// joins cells.
    pub(super) fn joined_places(
        &self,
        failed: &Rows<FormRow<'t>>,
        kept: &Rows<NewRow<'t>>,
        now: &[FormTable<'t>],
    ) -> Rows<Vec<Place>> {
        let mut found = Rows::new();
        for at in failed.keys().map(|(at, _)| *at).collect::<BTreeSet<_>>() {
            let Some((table, now)) = self.wanted.get(at).zip(now.get(at)) else {
                continue;
            };
            let first = span_rows(table.table);
            let spans = table.source_spans(&first, |row| kept.contains_key(&(at, row)));
            let marks = marks_of(&spans, &table.rows);
            let none = Marks::default();
            for (index, (own, read)) in table.rows.iter().zip(&now.rows).enumerate() {
                let slots = spans.get(index).map(|span| &*span.slots);
                let Some(mut places) = places_of(own, slots, read) else {
                    continue;
                };
                let read: Vec<_> = cells_of(read.row).collect();
                for (cell, place) in cells_of(own.row).zip(&mut places) {
                    let marks = marks.get(&id(cell)).unwrap_or(&none);
                    if let Place::Alone(to) = *place
                        && read.get(to).is_some_and(|back| marks.are_fewer(*back))
                    {
                        *place = Place::Grown;
                    }
                }
                found.insert((at, index), places);
            }
        }
        found
    }

    /// The nodes that the rows `failed` and the new rows `kept` hold in the source, which reads as `now` and has the cells
    /// of its joined rows at `places`.
    pub(super) fn settled(
        &mut self,
        failed: &Rows<FormRow<'t>>,
        kept: &Rows<NewRow<'t>>,
        now: &[FormTable<'t>],
        places: &Rows<Vec<Place>>,
    ) -> AddrSet<usize> {
        let mut settled = AddrSet::default();
        for &&(at, index) in &failed.keys().chain(kept.keys()).collect::<BTreeSet<_>>() {
            let wanted = self.wanted.get(at).and_then(|table| table.rows.get(index));
            let back = now.get(at).and_then(|table| table.rows.get(index));
            let Some((wanted, back)) = wanted.zip(back) else {
                continue;
            };
            if wanted.is_same(back) {
                settled.insert(id(wanted.row));
            }
            let places = places.get(&(at, index));
            for (at, (cell, own)) in cells_of(wanted.row).zip(&wanted.cells).enumerate() {
                let place = places.map_or(Some(Place::Alone(at)), |places| places.get(at).copied());
                if let Some(Place::Alone(to)) = place
                    && back.cells.get(to).is_some_and(|back| same_cell(own, back))
                {
                    settled.extend(written_nodes(cell, &self.named.whole).into_iter().map(id));
                }
            }
        }
        for at in kept.keys().map(|(at, _)| *at).collect::<HashSet<_>>() {
            if let Some((table, now)) = self.wanted.get(at).zip(now.get(at))
                && table.differing_rows(now).is_empty()
                && table.has_groups_of(now)
            {
                settled.insert(id(table.table));
                self.held_spans.extend(table.held_spans(now));
                let groups = list_of(table.table, "children").iter();
                let read = list_of(now.table, "children");
                let held = groups.zip(read).filter(|(group, read)| {
                    kind(*group) != NodeKind::Comment
                        || trees_equal(group.at("value"), read.at("value"))
                });
                settled.extend(held.map(|(group, _)| id(group)));
            }
        }
        for loss in &self.forms.losses {
            settled.remove(&id(loss.node));
        }
        for text in &self.forms.trimmed {
            settled.remove(text);
        }
        settled
    }

    /// Adds what the rows `failed` of the first write lose in the source, which reads as `now`, has the cells of its joined
    /// rows at `places` and holds the nodes `settled`.
    pub(super) fn report(
        &mut self,
        failed: &Rows<FormRow<'t>>,
        now: &[FormTable<'t>],
        places: &Rows<Vec<Place>>,
        settled: &AddrSet<usize>,
    ) {
        let mut known: AddrMap<usize, Vec<NodeLoss<'t>>> = AddrMap::default();
        for loss in &self.forms.losses {
            known.entry(id(loss.node)).or_default().push(*loss);
        }
        self.report_columns(now, places);
        for (&(at, index), wanted) in failed {
            let mut above = AddrMap::default();
            let nodes = placed_nodes(wanted.row, &self.named.whole, &mut above);
            let places = places.get(&(at, index));
            let taken = places.map(|places| self.unnamed_cells(wanted.row, places, settled));
            for node in nodes {
                for loss in known.get(&id(node)).into_iter().flatten() {
                    self.lose(*loss);
                }
            }
            let back = now.get(at).and_then(|table| table.rows.get(index));
            let Some(back) = back.filter(|_| !self.named.holds(wanted.row, &above)) else {
                continue;
            };
            for node in taken.into_iter().flatten() {
                self.lose(NodeLoss { node, field: None });
            }
            for (at, cell) in cells_of(wanted.row).enumerate() {
                let place = places.map_or(Some(Place::Alone(at)), |places| places.get(at).copied());
                let items = wanted.cells.get(at).map_or(&[][..], Vec::as_slice);
                if let Some(place) = place {
                    self.report_cell(cell, items, (place, back), &above);
                }
            }
        }
    }

    /// Adds what the content `items` of `cell` loses at its place in the row `back` of the source. `above` leads to the nodes
    /// around it.
    fn report_cell(
        &mut self,
        cell: V<'t>,
        items: &[Item<'t>],
        (place, back): (Place, &FormRow<'t>),
        above: &AddrMap<usize, usize>,
    ) {
        let read = match place {
            Place::Alone(to) | Place::Joined(to) => back.cells.get(to),
            Place::Grown => {
                if !self.named.holds(cell, above) {
                    self.lose(NodeLoss {
                        node: cell,
                        field: None,
                    });
                }
                return;
            }
            Place::Taken => return,
        };
        let read = read.map_or(&[][..], Vec::as_slice);
        if same_cell(items, read) {
            return;
        }
        let mut missing = missing_content(&mut self.read_forms, items, read, &self.named);
        let mut nodes = items.iter().flat_map(|item| &item.from);
        // The reports of the cells that a joined one takes in stand for what it holds beside its content.
        if missing.is_empty()
            && !matches!(place, Place::Joined(_))
            && !nodes.any(|node| loses_field(*node, &self.named))
        {
            // A cell that takes in more than its content does not read back itself.
            let node = cell.lookup("/children/0").unwrap_or(cell);
            missing.push(NodeLoss { node, field: None });
        }
        for loss in missing {
            if !self.named.holds(loss.node, above) {
                self.lose(loss);
            }
        }
    }

    /// Adds the lost columns of the tables with joined rows, where no other row has as many cells.
    fn report_columns(&mut self, now: &[FormTable<'t>], places: &Rows<Vec<Place>>) {
        for at in places.keys().map(|(at, _)| *at).collect::<BTreeSet<_>>() {
            let Some((table, now)) = self.wanted.get(at).zip(now.get(at)) else {
                continue;
            };
            let (node, field) = (table.table, "columns");
            let is_kept = list_of(node, field).len() == list_of(now.table, field).len();
            if !is_kept && !self.named.loses(node, field) {
                let field = Some(field);
                self.lose(NodeLoss { node, field });
            }
        }
    }

    /// The cells of `row` that others take in at `places` and that need a report of their own. The write compares cells by
    /// their number, so a report of a whole cell that is one of `settled` was for one that was taken in. The others need
    /// none where a report names their content.
    fn unnamed_cells(&self, row: V<'t>, places: &[Place], settled: &AddrSet<usize>) -> Vec<V<'t>> {
        let cells: Vec<_> = cells_of(row).zip(places).collect();
        let is_whole = |cell: V<'_>| self.named.whole.contains(&id(cell));
        let wrong = cells
            .iter()
            .filter(|(cell, _)| is_whole(*cell) && settled.contains(&id(*cell)));
        let wrong = wrong.count();
        let has_report = |cell: V<'t>| {
            // Its `<` widens the cell that takes it in, so no report of a mark names the count.
            if cell.get("colspan").is_some() && !self.named.loses(cell, "colspan") {
                return false;
            }
            let nodes = written_nodes(cell, &self.named.whole).into_iter().skip(1);
            nodes.map(id).any(|node| self.named.loses_content(node))
        };
        let taken = cells
            .iter()
            .filter(|(cell, place)| matches!(place, Place::Taken) && !is_whole(*cell));
        let open = taken
            .enumerate()
            .filter(|(at, (cell, _))| *at < wrong || !has_report(*cell));
        open.map(|(_, (cell, _))| *cell).collect()
    }
}
