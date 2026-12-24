//! Source records for table cells whose fragments omit public positions.
use super::{LazyPath, Range, Ranges, walk};
use crate::api::layout::{ScannedTables, TableEntry};
use crate::view::V;
use std::cell::OnceCell;
use std::collections::HashMap;

/// C2-W-150: a table row or cell that a continuation row joined omits `pos` (C2-A-158) and still has
/// a block record, placed where its source layout entry is, as carve-js places every block without
/// `pos` (carve#7117). `tables` holds the scanned tables of `source`, filled on first use.
pub(super) fn joined_rows<'t>(
    source: &str,
    tree: V<'_>,
    positions: &mut Ranges<'_>,
    values: &[V<'t>],
    joined: &mut Vec<V<'t>>,
    tables: &OnceCell<ScannedTables>,
) {
    let rows = pos_less_rows(&positions.all, values);
    if rows.is_empty() {
        return;
    }
    // Only a block of a table the layout walk reaches has a span.
    let scanned = tables.get_or_init(|| ScannedTables::new(source));
    let mut spans: HashMap<usize, HashMap<SpanKey, TableEntry>> = HashMap::new();
    for &(table, ..) in &rows {
        spans
            .entry(table)
            .or_insert_with(|| match (positions.all.get(table), values.get(table)) {
                (Some(range), Some(&value)) if layout_reaches(tree, range.path.node) => {
                    layout_spans(source, scanned, value, range)
                }
                _ => HashMap::new(),
            });
    }
    let breaks: Vec<usize> = memchr_lines(source);
    let line_of = |at: usize| breaks.partition_point(|&brk| brk < at) + 1;
    let mut index = JoinIndex::new(positions);
    for (table, group, row_at, row) in rows {
        let (Some(range), Some(table_spans)) = (positions.all.get(table), spans.get(&table)) else {
            continue;
        };
        let group_path = format!("{}/children/{group}", range.path.as_str());
        let (Some(&parent), Ok(at)) =
            (index.groups.get(group_path.as_str()), u32::try_from(row_at))
        else {
            continue;
        };
        let place = Place {
            path: format!("{group_path}/children/{row_at}"),
            key: (group, row_at),
            source,
            spans: table_spans,
            line_of: &line_of,
        };
        let Some(holder) = index.row_holder(positions, &place, (parent, at), row, joined) else {
            continue;
        };
        index.place_cells(positions, &place, holder, row, joined);
    }
}

/// Where `joined_rows` places the blocks of one row: the row's path and its table's layout spans.
struct Place<'p, L: Fn(usize) -> usize> {
    path: String,
    /// The indexes of the row's group and of the row in it.
    key: (usize, usize),
    source: &'p str,
    spans: &'p HashMap<SpanKey, TableEntry>,
    line_of: &'p L,
}

/// The start and end of each layout entry of a table, by group, row and (for a cell) column: its
/// rows with continuation lines and its joined cells.
fn layout_spans(
    source: &str,
    scanned: &ScannedTables,
    table: V<'_>,
    range: &Range<'_>,
) -> HashMap<SpanKey, TableEntry> {
    crate::api::layout::table_entries(source, scanned, table, range.start, range.end)
        .into_iter()
        .map(|entry| ((entry.group, entry.row, entry.column), entry))
        .collect()
}

/// A layout entry of a table: its group, row and (for a cell) column.
type SpanKey = (usize, usize, Option<usize>);

/// Whether the layout walk (`api::layout`) reaches the node at `path`: it descends only through
/// core slots and claimed bodies, never into the children of an include.
fn layout_reaches(tree: V<'_>, path: Option<&walk::PathNode<'_>>) -> bool {
    let mut segments = Vec::new();
    let mut at = path;
    while let Some(node) = at {
        segments.push(&node.segment);
        at = node.previous;
    }
    let mut node = tree;
    let mut steps = segments.into_iter().rev();
    while let Some(segment) = steps.next() {
        let Some(ty) = node.ty().as_str() else {
            return false;
        };
        let walk::Segment::Key(slot) = segment else {
            return false;
        };
        let Some(value) = layout_slot(node, crate::ast::NodeKind::from_name(ty), slot, &mut steps) else {
            return false;
        };
        node = if let Some(items) = value.as_array() {
            let Some(walk::Segment::Index(index)) = steps.next() else {
                return false;
            };
            let Some(item) = items.get(*index) else {
                return false;
            };
            item
        } else if value.is_object() {
            value
        } else {
            return false;
        };
    }
    node.ty().as_str().is_some()
}

/// A named slot adds its key between the slots object and the array.
fn layout_slot<'a, 'p>(
    node: V<'a>,
    ty: crate::ast::NodeKind,
    slot: &str,
    steps: &mut impl Iterator<Item = &'p walk::Segment<'p>>,
) -> Option<V<'a>> {
    match slot {
        "children" if ty == crate::ast::NodeKind::Include => None,
        "children" | "title" | "caption" | "fallback" => node.get(slot),
        "slots" => {
            let walk::Segment::Key(name) = steps.next()? else { return None };
            node.get(slot)?.get(name)
        }
        _ => None,
    }
}

/// The offsets of the line breaks of a source.
fn memchr_lines(source: &str) -> Vec<usize> {
    source
        .bytes()
        .enumerate()
        .filter_map(|(at, byte)| (byte == b'\n').then_some(at))
        .collect()
}

/// What `joined_rows` looks up, indexed once per call.
struct JoinIndex {
    /// The holder of the children of each table group, by the group's path.
    groups: HashMap<String, u32>,
    /// The range of each item of a `children` list, by holder and index.
    siblings: HashMap<(u32, u32), usize>,
    /// The holder of the children of a node without a range, by the holder above it and its index.
    unranged: HashMap<(u32, u32), u32>,
    /// The holder of the children of a range, by the range.
    holder_of: HashMap<u32, u32>,
}

impl JoinIndex {
    fn new(positions: &Ranges<'_>) -> Self {
        let mut holder_of = HashMap::new();
        let mut unranged = HashMap::new();
        for (at, holder) in positions.holders.iter().enumerate() {
            let Ok(at) = u32::try_from(at) else {
                break;
            };
            match (holder.range, holder.up, holder.index) {
                (Some(range), ..) => {
                    holder_of.insert(range, at);
                }
                (None, Some(up), Some(index)) => {
                    unranged.insert((up, index), at);
                }
                _ => {}
            }
        }
        let mut groups = HashMap::new();
        let mut siblings = HashMap::new();
        for (at, range) in positions.all.iter().enumerate() {
            let Ok(own) = u32::try_from(at) else {
                break;
            };
            if let Some(parent) = range.holder {
                siblings.insert((parent, range.index), at);
            }
            if matches!(range.kind, "table_head" | "table_body" | "table_foot")
                && let Some(&holder) = holder_of.get(&own)
            {
                groups.insert(range.path.as_str().to_owned(), holder);
            }
        }
        Self {
            groups,
            siblings,
            unranged,
            holder_of,
        }
    }

    /// The holder of a row's cells; a row without `pos` gets its range first, where its layout
    /// entry places it.
    fn row_holder<'t, L: Fn(usize) -> usize>(
        &mut self,
        positions: &mut Ranges<'_>,
        place: &Place<'_, L>,
        (parent, at): (u32, u32),
        row: V<'t>,
        joined: &mut Vec<V<'t>>,
    ) -> Option<u32> {
        if row.pos().is_some() {
            let range = self.siblings.get(&(parent, at))?;
            return self.holder_of.get(&u32::try_from(*range).ok()?).copied();
        }
        let holder = self.unranged.get(&(parent, at)).copied();
        if let Some(span) = place.spans.get(&(place.key.0, place.key.1, None)) {
            let made = self.place(
                positions,
                place.path.clone(),
                "table_row",
                (span.start, span.end),
                (parent, at),
                place.line_of,
            )?;
            joined.push(row);
            if let Some(entry) = holder.and_then(|at| positions.holders.get_mut(at as usize)) {
                entry.range = Some(made);
            }
        }
        holder
    }

    /// The ranges of the cells of a row that have no `pos` and a layout entry.
    fn place_cells<'t, L: Fn(usize) -> usize>(
        &mut self,
        positions: &mut Ranges<'_>,
        place: &Place<'_, L>,
        holder: u32,
        row: V<'t>,
        joined: &mut Vec<V<'t>>,
    ) {
        let cells = row.at("children");
        for (column, cell) in cells
            .as_array()
            .into_iter()
            .flat_map(crate::view::Arr::iter)
            .enumerate()
        {
            let (None, Some(span), Ok(at)) = (
                cell.pos(),
                place.spans.get(&(place.key.0, place.key.1, Some(column))),
                u32::try_from(column),
            ) else {
                continue;
            };
            let path = format!("{}/children/{column}", place.path);
            let column = at;
            let cell_holder = self.unranged.get(&(holder, column)).copied();
            let Some(made) = self.place(
                positions,
                path,
                "table_cell",
                (span.start, span.end),
                (holder, column),
                place.line_of,
            ) else {
                continue;
            };
            joined.push(cell);
            if let Some(parent) = cell_holder
                && let Some(entry) = positions.holders.get_mut(parent as usize)
            {
                entry.range = Some(made);
                self.place_paragraph(positions, place, parent, cell, &span.fragments, joined);
            }
        }
    }

    /// C2-A-158 omits the paragraph position as well. Its holder is what
    /// makes each positioned child an inline record under C2-W-140.
    fn place_paragraph<'t, L: Fn(usize) -> usize>(
        &mut self,
        positions: &mut Ranges<'_>,
        place: &Place<'_, L>,
        parent: u32,
        cell: V<'t>,
        fragments: &[(usize, usize)],
        joined: &mut Vec<V<'t>>,
    ) {
        let Some(&holder) = self.unranged.get(&(parent, 0)) else {
            return;
        };
        let Some(range) = positions
            .holders
            .get(parent as usize)
            .and_then(|entry| entry.range)
            .and_then(|at| positions.all.get(at as usize))
        else {
            return;
        };
        let path = format!("{}/children/0", range.path.as_str());
        let span = (range.start, range.end);
        let paragraph = cell.at("children").item(0);
        if paragraph.ty() == "cell_paragraph"
            && let Some(made) = self.place(
                positions,
                path,
                "cell_paragraph",
                span,
                (parent, 0),
                place.line_of,
            )
        {
            let Some(entry) = positions.holders.get_mut(holder as usize) else {
                return;
            };
            entry.range = Some(made);
            joined.push(paragraph);
            let ranges = crate::write::joined_text_ranges(place.source, fragments, paragraph);
            for text in ranges {
                let index = text.index;
                let Ok(child) = u32::try_from(index) else {
                    continue;
                };
                let Some(range) = positions.all.get(made as usize) else {
                    return;
                };
                let path = format!("{}/children/{index}", range.path.as_str());
                if self
                    .place(
                        positions,
                        path,
                        "text",
                        (text.bytes.start, text.bytes.end),
                        (holder, child),
                        place.line_of,
                    )
                    .is_some()
                {
                    joined.push(paragraph.at("children").item(index));
                }
            }
        }
    }

    /// Adds the range of a block without `pos` at `path`, item `at` of the children of `parent`, and
    /// links it to its siblings; the new range's index.
    fn place(
        &mut self,
        positions: &mut Ranges<'_>,
        path: String,
        kind: &'static str,
        (start, end): (usize, usize),
        (parent, at): (u32, u32),
        line_of: &impl Fn(usize) -> usize,
    ) -> Option<u32> {
        let made = u32::try_from(positions.all.len()).ok()?;
        let prev = at
            .checked_sub(1)
            .and_then(|before| self.siblings.get(&(parent, before)).copied())
            .and_then(|before| u32::try_from(before).ok());
        let next = self.siblings.get(&(parent, at + 1)).copied();
        let text = OnceCell::new();
        let _ = text.set(path);
        positions.all.push(Range {
            start,
            end,
            path: LazyPath { node: None, text },
            kind,
            start_line: line_of(start),
            end_line: line_of(end.saturating_sub(1).max(start)),
            has_attrs: false,
            lifted_attrs: false,
            footnote_key: None,
            form_block: false,
            form_line: false,
            image_line: false,
            holder: Some(parent),
            index: at,
            prev,
            joined: true,
            synthetic: false,
        });
        self.siblings.insert((parent, at), made as usize);
        if let Some(next) = next.and_then(|after| positions.all.get_mut(after)) {
            next.prev = Some(made);
        }
        Some(made)
    }
}

/// The table rows without `pos` or with a cell without one: the table's range, the group and row
/// indexes, and the row.
fn pos_less_rows<'t>(ranges: &[Range<'_>], values: &[V<'t>]) -> Vec<(usize, usize, usize, V<'t>)> {
    let mut rows = Vec::new();
    for (table, (range, value)) in ranges.iter().zip(values).enumerate() {
        if range.kind != "table" {
            continue;
        }
        let groups = value.at("children");
        let groups = groups
            .as_array()
            .into_iter()
            .flat_map(crate::view::Arr::iter);
        for (group, rows_of) in groups.enumerate() {
            let list = rows_of.at("children");
            let list = list.as_array().into_iter().flat_map(crate::view::Arr::iter);
            for (index, row) in list.enumerate() {
                if row.ty() == "table_row"
                    && (row.pos().is_none()
                        || row
                            .at("children")
                            .as_array()
                            .is_some_and(|cells| cells.iter().any(|cell| cell.pos().is_none())))
                {
                    rows.push((table, group, index, row));
                }
            }
        }
    }
    rows
}
