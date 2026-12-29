//! C2-W-124: the losses of the rows that a source does not hold. Where it joins cells of a row, those behind the joined
//! ones stand at another place, so the pipes in a joined cell tell the place of each cell.

use super::cell_forms::{HOSTED, Item, NodeLoss, list_of, same_cell};
use super::form_tables::{
    FormRow, FormTable, NewRow, cells_of, is_mark, loses_field, missing_content,
};
use super::reports::Named;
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

/// The number of pipes in the strings of `value`, without those in the fields beside the content that a report of
/// `lost` names. The source has the pipe of a name that reads as another one.
fn pipes_in(value: V<'_>, lost: Option<&Named<'_>>) -> usize {
    if let Some(text) = value.as_str() {
        return text.matches('|').count();
    }
    if let Some(items) = value.as_array() {
        return items.iter().map(|item| pipes_in(item, lost)).sum();
    }
    let mut count = 0;
    if value.is_object() {
        value.each(&mut |name, field| {
            let is_lost = lost.is_some_and(|lost| lost.loses(value, name));
            let is_beside = HOSTED.contains(&name) || matches!(name, "metadata" | "data");
            if !(is_lost && is_beside) {
                count += pipes_in(field, lost);
            }
        });
    }
    count
}

/// What stands between the pipes of the row `own`, written with the slots `slots`: its cells, or `None` for a mark.
fn written_cells<'t>(own: &FormRow<'t>, slots: Option<&[Slot<'_>]>) -> Vec<Option<V<'t>>> {
    let cells = list_of(own.row, "children");
    let Some(slots) = slots else {
        let cells = cells.iter();
        return cells.map(|cell| (!is_mark(cell)).then_some(cell)).collect();
    };
    let slots = slots.iter().map(|slot| match slot {
        Slot::Cell(at) if mark_of(own.row, slot).is_none() => cells.get(*at),
        _ => None,
    });
    slots.collect()
}

/// The places of the cells of the row `own`, written with the slots `slots`, in its source `read`. `None` where the source
/// joins no cells, or where the pipes do not add up, as beside a cell that lost a pipe of its own. The source has none of the
/// attributes that a report of `lost` names.
fn places_of(
    own: &FormRow<'_>,
    slots: Option<&[Slot<'_>]>,
    read: &FormRow<'_>,
    lost: Option<&Named<'_>>,
) -> Option<Vec<Place>> {
    let own = written_cells(own, slots);
    let read = list_of(read.row, "children");
    // A mark that joins nothing reads as a text, which is a cell more.
    let has_more =
        read.iter().filter(|cell| !is_mark(*cell)).count() > own.iter().flatten().count();
    if read.len() > own.len() || (read.len() == own.len() && !has_more) {
        return None;
    }
    let content = |cell: V<'_>| pipes_in(cell.at("children"), lost);
    // The attributes of a cell stand in front of its content, so another cell takes them in too.
    let attributes = |cell: V<'_>| {
        let is_lost = lost.is_some_and(|lost| lost.loses(cell, "attrs"));
        usize::from(!is_lost) * pipes_in(cell.at("attrs"), lost)
    };
    // Each pipe of the source stands in a cell or ends one, so a cell starts behind the same number of pipes in both.
    let mut own = own.into_iter().peekable();
    let mut places = Vec::new();
    let mut contents = 0;
    let mut start = 0;
    let mut own_start = 0;
    for back in read {
        let end = start + content(back);
        let first = own.next_if(|_| own_start == start);
        if let Some(cell) = first {
            own_start += cell.map_or(0, content) + 1;
        }
        let mut taken = 0;
        while own_start <= end
            && let Some(next) = own.next()
        {
            own_start += next.map_or(0, |cell| attributes(cell) + content(cell)) + 1;
            taken += usize::from(next.is_some());
        }
        if first.flatten().is_some() {
            if is_mark(back) {
                return None;
            }
            // The pipe of a cell can end it in the source, which holds only a part of it then.
            places.push(if taken > 0 || own_start > end + 1 {
                Place::Joined(contents)
            } else {
                Place::Alone(contents)
            });
        }
        places.extend(std::iter::repeat_n(Place::Taken, taken));
        contents += usize::from(!is_mark(back));
        start = end + 1;
    }
    (own.next().is_none() && own_start == start).then_some(places)
}

/// A cell of the tree and the one at its place in the source.
struct PlacedCell<'r, 't> {
    cell: V<'t>,
    items: &'r [Item<'t>],
    read: V<'t>,
    read_items: &'r [Item<'t>],
}

impl PlacedCell<'_, '_> {
    /// Whether the source holds the content of the cell.
    fn is_held(&self) -> bool {
        same_cell(self.items, self.read_items)
    }
}

/// The cells of the row `wanted` that stand alone in its source, which reads as `back`, at their `places`, or at their own
/// ones where it joins no cells.
fn placed_cells<'r, 't>(
    wanted: &'r FormRow<'t>,
    back: &'r FormRow<'t>,
    places: Option<&'r [Place]>,
) -> impl Iterator<Item = PlacedCell<'r, 't>> {
    let read: Vec<_> = cells_of(back.row).zip(&back.cells).collect();
    let cells = cells_of(wanted.row).zip(&wanted.cells).enumerate();
    cells.filter_map(move |(at, (cell, items))| {
        let place = places.map_or(Some(Place::Alone(at)), |places| places.get(at).copied());
        let Some(Place::Alone(to)) = place else {
            return None;
        };
        let (read, read_items) = *read.get(to)?;
        Some(PlacedCell {
            cell,
            items,
            read,
            read_items,
        })
    })
}

/// Whether the reports at `steps`, which lead to a field of `cell` or to a value inside one, stand for all that the cell
/// `read` of the source has otherwise in `field`.
fn is_named(cell: V<'_>, read: V<'_>, field: &str, steps: &[String]) -> bool {
    let inside = steps.iter().filter_map(|step| {
        let below = step.strip_prefix(field)?;
        (below.is_empty() || below.starts_with('/')).then_some(below)
    });
    let inside: Vec<_> = inside.collect();
    if inside.is_empty() || inside.contains(&"") {
        return !inside.is_empty();
    }
    let without_named = |cell: V<'_>| {
        let mut value = cell.at(field).to_value();
        for below in &inside {
            if let Some(value) = value.pointer_mut(below) {
                value.take();
            }
        }
        value
    };
    let (own, read) = (without_named(cell), without_named(read));
    trees_equal(V::Json(&own), V::Json(&read))
}

/// Whether each cell and mark of the row `own`, written with the slots `slots`, stands at its place in the source `read`.
/// A joined cell and a split one leave the number of cells as it was, but not the pipes in each. The source can have none
/// of those in what `lost` names.
fn is_in_place(
    own: &FormRow<'_>,
    slots: Option<&[Slot<'_>]>,
    read: &FormRow<'_>,
    lost: &Named<'_>,
) -> bool {
    let cells = written_cells(own, slots);
    let backs = list_of(read.row, "children");
    let mut contents = own.cells.iter().zip(&read.cells);
    cells.len() == backs.len()
        && own.cells.len() == read.cells.len()
        && cells.iter().zip(backs).all(|(cell, back)| {
            let Some(cell) = cell else {
                return is_mark(back);
            };
            let is_held = contents
                .next()
                .is_some_and(|(own, items)| same_cell(own, items));
            let has_pipes_of = |lost| {
                let content = |cell: V<'_>| pipes_in(cell.at("children"), lost);
                content(*cell) == content(back)
            };
            !is_mark(back) && (is_held || has_pipes_of(None) || has_pipes_of(Some(lost)))
        })
}

/// The rows of a source whose cells have a known place.
#[derive(Default)]
pub(super) struct RowPlaces {
    /// The places of the cells in the rows that join some.
    pub(super) joined: Rows<Vec<Place>>,
    /// The rows with each cell at its own place.
    in_place: BTreeSet<(usize, usize)>,
}

impl<'t> TableRepair<'t> {
    /// The places of the cells in the tables of the rows `failed` in their source, which has the new rows `kept` and reads as `now`.
    pub(super) fn row_places(
        &self,
        failed: &Rows<FormRow<'t>>,
        kept: &Rows<NewRow<'t>>,
        now: &[FormTable<'t>],
    ) -> RowPlaces {
        let mut found = RowPlaces::default();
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
                // A report can name attributes that the source holds, since the write compares the cells by their number.
                let places = places_of(own, slots, read, None);
                let places = places.or_else(|| places_of(own, slots, read, Some(&self.named)));
                let Some(mut places) = places else {
                    if is_in_place(own, slots, read, &self.named) {
                        found.in_place.insert((at, index));
                    }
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
                found.joined.insert((at, index), places);
            }
        }
        found
    }

    /// The nodes that the rows `failed` and the new rows `kept` hold in the source, which reads as `now` and has the cells
    /// of its rows at `rows`.
    pub(super) fn settled(
        &mut self,
        failed: &Rows<FormRow<'t>>,
        kept: &Rows<NewRow<'t>>,
        now: &[FormTable<'t>],
        rows: &RowPlaces,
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
            let places = rows.joined.get(&(at, index)).map(Vec::as_slice);
            let is_placed = places.is_some() || rows.in_place.contains(&(at, index));
            for placed in placed_cells(wanted, back, places).filter(PlacedCell::is_held) {
                let (cell, read) = (placed.cell, placed.read);
                settled.extend(written_nodes(cell, &self.named.whole).into_iter().map(id));
                if is_placed {
                    let lost = self.named.lost_fields(cell, read);
                    self.lost_fields.insert(id(cell), lost);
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
                self.lost_fields.insert(id(node), Vec::new());
            }
            self.report_fields(wanted.row);
            for (at, cell) in cells_of(wanted.row).enumerate() {
                let place = places.map_or(Some(Place::Alone(at)), |places| places.get(at).copied());
                let items = wanted.cells.get(at).map_or(&[][..], Vec::as_slice);
                if let Some(place) = place {
                    self.report_cell(cell, items, (place, back), &above);
                }
            }
        }
    }

    /// Notes the lost fields of the cells whose content the source, which reads as `now`, holds at a known place. `places`
    /// has those of the cells that do not stand at theirs. The reports of a row that was written again can miss some, and
    /// nothing else compares the fields of the other rows.
    pub(super) fn read_cell_fields(&mut self, now: &[FormTable<'t>], places: &RowPlaces) {
        for (at, (table, now)) in self.wanted.iter().zip(now).enumerate() {
            if table.rows.len() != now.rows.len() {
                continue;
            }
            for (index, (own, back)) in table.rows.iter().zip(&now.rows).enumerate() {
                let place = (at, index);
                let joined = places.joined.get(&place).map(Vec::as_slice);
                // Most cells lose no field, and the comparison of the contents costs the most.
                let lost = placed_cells(own, back, joined).filter_map(|placed| {
                    let fields = self.unnamed_fields(placed.cell, placed.read);
                    (!fields.is_empty()).then_some((placed, fields))
                });
                let lost: Vec<_> = lost.collect();
                // A mark that reads as a text is a cell more, which can move the others.
                let has_places =
                    || joined.is_some() || places.in_place.contains(&place) || own.is_same(back);
                if lost.is_empty() || !has_places() {
                    continue;
                }
                for (placed, fields) in lost.into_iter().filter(|(placed, _)| placed.is_held()) {
                    let node = placed.cell;
                    self.cell_fields
                        .extend(fields.into_iter().map(|field| NodeLoss {
                            node,
                            field: Some(field),
                        }));
                }
            }
        }
    }

    /// The fields of `cell` that the cell `read` of the source has otherwise and that no report of the write names.
    fn unnamed_fields(&self, cell: V<'t>, read: V<'t>) -> Vec<&'static str> {
        if self.named.whole.contains(&id(cell)) {
            return Vec::new();
        }
        let mut lost = self.named.lost_fields(cell, read);
        if !lost.is_empty() {
            let steps = self.named.steps_of(self.trees.supplied_node(cell));
            lost.retain(|field| {
                // A lost language can read as attributes, which are none that the tree has.
                (*field != "attrs" || cell.get(field).is_some())
                    && !is_named(cell, read, field, steps)
            });
        }
        lost
    }

    /// Adds the lost fields of the cells of `row` whose content the source holds. A report of the whole cell stood for them
    /// and goes with the settled ones.
    fn report_fields(&mut self, row: V<'t>) {
        for cell in cells_of(row) {
            let lost = self.lost_fields.get(&id(cell)).cloned();
            for field in lost.into_iter().flatten() {
                self.named.whole.remove(&id(cell));
                if !self.named.loses(cell, field) {
                    let field = Some(field);
                    self.lose(NodeLoss { node: cell, field });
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
