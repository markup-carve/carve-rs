//! The tables of a tree or of its source by row and cell, in the form a source can hold (`cell_forms.rs`).

use super::cell_forms::{
    CellForms, HOSTED, Item, NodeLoss, is_blank, is_qualified, list_of, same_cell, value_of,
};
use super::recorded::Recorded;
use super::reports::{CONTENT_FIELDS, Named, frame};
use super::span_rows::SpanRow;
use crate::ast::NodeKind;
use crate::view::{Arr, V};
use crate::write::Pool;
use crate::write::facts::Entry;
use crate::write::independent_losses::node_key;
use crate::write::node::{id, is_inline_parent, kind, trees_equal};
use crate::write::spans::written_columns;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};

#[derive(Clone)]
pub(super) struct FormRow<'t> {
    pub(super) row: V<'t>,
    pub(super) cells: Vec<Vec<Item<'t>>>,
}

#[derive(Clone)]
pub(super) struct NewRow<'t> {
    pub(super) form: FormRow<'t>,
    pub(super) lines: Vec<String>,
    /// Whether a cell takes in another one, so that no table holds the row as its form says.
    pub(super) is_short: bool,
}

pub(super) struct FormTable<'t> {
    pub(super) table: V<'t>,
    pub(super) rows: Vec<FormRow<'t>>,
    /// The slots of each row; empty for a table without spans, and for one that a source reads as.
    pub(super) spans: Vec<SpanRow<'t>>,
}

fn rows_of(group: V<'_>) -> impl Iterator<Item = V<'_>> {
    let rows = list_of(group, "children").iter();
    rows.filter(|row| kind(*row) == NodeKind::TableRow)
}

fn groups_of(table: V<'_>) -> impl Iterator<Item = V<'_>> {
    let groups = list_of(table, "children").iter();
    groups.filter(|group| kind(*group) != NodeKind::Comment)
}

/// The rows of `table`, group by group.
pub(super) fn rows_in(table: V<'_>) -> impl Iterator<Item = V<'_>> {
    groups_of(table).flat_map(rows_of)
}

pub(super) fn is_mark(cell: V<'_>) -> bool {
    cell.get("span").is_some() && list_of(cell, "children").is_empty()
}

/// The cells of a row without the marks of a span, which a tree with counts does not hold.
pub(super) fn cells_of(row: V<'_>) -> impl Iterator<Item = V<'_>> {
    list_of(row, "children")
        .iter()
        .filter(|cell| !is_mark(*cell))
}

fn content_of(cell: V<'_>) -> Arr<'_> {
    list_of(cell, "children")
        .first()
        .filter(|block| kind(*block) == NodeKind::CellParagraph)
        .map_or_else(Arr::empty, |block| list_of(block, "children"))
}

impl<'t> FormTable<'t> {
    pub(super) const fn empty(table: V<'t>) -> Self {
        Self {
            table,
            rows: Vec::new(),
            spans: Vec::new(),
        }
    }

    /// The rows of `table`, which its source reads as `back`.
    pub(super) fn of(
        forms: &mut CellForms<'t>,
        table: V<'t>,
        back: Option<&FormTable<'t>>,
    ) -> Self {
        let mut rows = Vec::new();
        for (at, row) in rows_in(table).enumerate() {
            let back = back.and_then(|back| back.rows.get(at));
            let cells = cells_of(row).enumerate().map(|(at, cell)| {
                let back = back.and_then(|back| back.cells.get(at));
                forms.cell(content_of(cell), back.map(Vec::as_slice))
            });
            let cells = cells.collect();
            rows.push(FormRow { row, cells });
        }
        Self {
            rows,
            ..Self::empty(table)
        }
    }

    /// The indexes of the rows that `other` holds in another form; every row where the numbers of rows differ.
    pub(super) fn differing_rows(&self, other: &FormTable<'_>) -> Vec<usize> {
        let has_rows = self.rows.len() == other.rows.len();
        let differs = |at: &usize| {
            let pair = self.rows.get(*at).zip(other.rows.get(*at));
            !has_rows || pair.is_none_or(|(a, b)| !a.is_same(b))
        };
        (0..self.rows.len()).filter(differs).collect()
    }

    /// The indexes of the rows that `other` loses something of, or that are written again without the blanks of their lost
    /// breaks. Where cells cross rows, a mark of a span that is no cell adds nothing.
    pub(super) fn lossy_rows(&self, other: &FormTable<'_>) -> Vec<usize> {
        let mut rows = self.differing_rows(other);
        if !rows.is_empty() && self.crosses_rows() {
            rows.retain(|at| {
                let pair = self.rows.get(*at).zip(other.rows.get(*at));
                pair.is_none_or(|(row, other)| !row.is_held_by(other))
            });
        }
        let lossy: BTreeSet<_> = rows.iter().copied().collect();
        let padded = self.rows.iter().enumerate();
        let padded = padded.filter(|(at, row)| row.has_lost_padding() && !lossy.contains(at));
        let padded = padded.map(|(at, _)| at);
        rows.extend(padded);
        rows
    }

    /// Whether the groups of `other` have the same numbers of rows, with the same comments between them.
    pub(super) fn has_groups_of(&self, other: &FormTable<'t>) -> bool {
        let groups = |table| {
            let groups = list_of(table, "children").iter();
            groups.map(|group| (kind(group), list_of(group, "children").len()))
        };
        groups(self.table).eq(groups(other.table))
    }

    /// The cells with the same marks and counts of a span as those at their places in `other`.
    pub(super) fn held_spans(&self, other: &FormTable<'_>) -> Vec<usize> {
        let mut held = Vec::new();
        for (row, read) in self.rows.iter().zip(&other.rows) {
            let cells = list_of(row.row, "children").iter();
            for (cell, read) in cells.zip(list_of(read.row, "children")) {
                let is_same = |field: &&str| trees_equal(cell.at(field), read.at(field));
                if ["span", "colspan", "rowspan"].iter().all(is_same) {
                    held.push(id(cell));
                }
            }
        }
        held
    }

    /// Whether a cell reaches into another row.
    pub(super) fn crosses_rows(&self) -> bool {
        self.rows
            .iter()
            .flat_map(|row| list_of(row.row, "children"))
            .any(|cell| cell.get("rowspan").is_some() || cell.at("span") == "rowspan")
    }

    /// Tables with the rows `forms`, by index: each row in a table of its own, or `among_all` rows.
    pub(super) fn parts(
        &self,
        pool: &'t Pool,
        forms: &BTreeMap<usize, &FormRow<'t>>,
        among_all: bool,
        named: &Named<'_>,
        recorded: &Recorded,
    ) -> Vec<Part<'t>> {
        let mut parts = Vec::new();
        let mut groups = Vec::new();
        let mut layout = Vec::new();
        let mut at = 0;
        for group in groups_of(self.table) {
            let mut rows = Vec::new();
            for row in rows_of(group) {
                let index = at;
                at += 1;
                let own = self.rows.get(index).filter(|_| among_all);
                let Some(form) = forms.get(&index).copied().or(own) else {
                    continue;
                };
                let written = row_with(pool, named, row, &form.cells);
                if among_all {
                    let place = format!("/children/{}/children/{}", groups.len(), rows.len());
                    layout.extend(recorded.at(row, &form.cells, &place));
                    rows.push(written);
                } else {
                    let alone = self.alone(pool, group, index, written);
                    let above = alone.rows.len() - 1;
                    let columns = alone.rows.last().map_or(1, |row| columns_of(*row));
                    let place = format!("/children/0/children/{above}");
                    let layout = recorded.at(row, &form.cells, &place);
                    let group = named.copy_with(pool, group, &alone.rows);
                    parts.push(Part {
                        table: table_of(pool, &[group], columns),
                        above,
                        indexes: vec![index],
                        layout: alone.layout(layout, &place),
                    });
                }
            }
            groups.push(named.copy_with(pool, group, &rows));
        }
        if among_all {
            parts.push(Part {
                table: table_of(pool, &groups, list_of(self.table, "columns").len()),
                above: 0,
                indexes: (0..self.rows.len()).collect(),
                layout,
            });
        }
        parts
    }
}

/// The backticks in the texts of `node`, and whether it holds a code span.
fn backticks_of(node: V<'_>) -> (usize, bool) {
    match kind(node) {
        NodeKind::Text => (value_of(node).matches('`').count(), false),
        NodeKind::Code => (0, true),
        _ => list_of(node, "children")
            .iter()
            .map(backticks_of)
            .fold((0, false), |a, b| (a.0 + b.0, a.1 || b.1)),
    }
}

impl FormRow<'_> {
    /// CC-9347, CC-9348: whether a soft break at the edge of a cell would leave a blank in a row where a backtick of one
    /// cell pairs with one of a later cell without its escape.
    fn has_lost_padding(&self) -> bool {
        let is_soft = |node: Option<V<'_>>| node.map(kind) == Some(NodeKind::SoftBreak);
        let has_edge = cells_of(self.row)
            .map(content_of)
            .any(|nodes| is_soft(nodes.first()) || is_soft(nodes.last()));
        let mut has_pair = false;
        has_edge
            && self.cells.iter().any(|items| {
                let ticks = items.iter().map(|item| backticks_of(item.node));
                let (texts, code) = ticks.fold((0, false), |a, b| (a.0 + b.0, a.1 || b.1));
                let is_paired = has_pair && (texts > 0 || code);
                has_pair |= texts > 1;
                is_paired
            })
    }

    /// The row with the cells of `read`, the ones that the row takes in left empty; `None` where it has more cells.
    pub(super) fn as_read(&self, read: &Self) -> Option<Self> {
        let count = read.cells.len();
        let mut cells = read.cells.clone();
        cells.resize(self.cells.len(), Vec::new());
        (1..=self.cells.len()).contains(&count).then_some(Self {
            row: self.row,
            cells,
        })
    }

    /// Whether nothing but the content of its cells and the marks of spans is written for the row.
    pub(super) fn is_bare(&self) -> bool {
        let is_plain = |cell: V<'_>| {
            let mut plain = true;
            cell.each(&mut |name, value| {
                plain &= matches!(
                    name,
                    "type" | "children" | "pos" | "span" | "colspan" | "rowspan"
                ) || value.is_null()
                    || value.as_bool() == Some(false);
            });
            plain
        };
        let mut cells = list_of(self.row, "children").iter();
        self.row.get("attrs").is_none() && cells.all(is_plain)
    }

    /// Whether `other` holds each cell at its place.
    pub(super) fn is_held_by(&self, other: &FormRow<'_>) -> bool {
        let mut cells = self.cells.iter().enumerate();
        cells.all(|(at, cell)| {
            let read = other.cells.get(at).map_or(&[][..], Vec::as_slice);
            same_cell(cell, read)
        })
    }

    pub(super) fn is_same(&self, other: &FormRow<'_>) -> bool {
        self.cells.len() == other.cells.len()
            && self
                .cells
                .iter()
                .zip(&other.cells)
                .all(|(a, b)| same_cell(a, b))
    }

    /// Whether the cells of `read` have the fields of these cells that their source writes beside the content, without
    /// those that a report names.
    pub(super) fn has_fields_of(&self, read: &FormRow<'_>, named: &Named<'_>) -> bool {
        cells_of(self.row)
            .zip(cells_of(read.row))
            .all(|(cell, other)| {
                ["header", "align", "valign"].iter().all(|field| {
                    named.loses(cell, field) || trees_equal(cell.at(field), other.at(field))
                })
            })
    }
}

/// A table with some rows of another one, without what stands around the rows, and the index there of each of them.
pub(super) struct Part<'t> {
    pub(super) table: V<'t>,
    pub(super) indexes: Vec<usize>,
    /// The number of rows in front of them that are none of the table.
    pub(super) above: usize,
    /// The recorded lines of the rows, by paths below the table.
    pub(super) layout: Vec<Entry>,
}

/// A cell paragraph with the content `items`.
fn paragraph_of<'t>(pool: &'t Pool, items: &[Item<'t>]) -> V<'t> {
    let nodes: Vec<_> = items.iter().map(|item| item.node).collect();
    let paragraph = json!({"type": "cell_paragraph", "children": []});
    frame(pool, V::Json(pool.json(paragraph)), &nodes)
}

fn row_with<'t>(pool: &'t Pool, named: &Named<'_>, row: V<'t>, cells: &[Vec<Item<'t>>]) -> V<'t> {
    let mut contents = cells.iter();
    let cells = list_of(row, "children").iter().map(|cell| {
        if is_mark(cell) {
            return cell;
        }
        let content = paragraph_of(pool, contents.next().map_or(&[], Vec::as_slice));
        named.copy_with(pool, cell, &[content])
    });
    let cells: Vec<_> = cells.collect();
    named.copy_with(pool, row, &cells)
}

/// The columns of a row on its own, as it is written. The marks of a colspan are counted at its cell.
fn columns_of(row: V<'_>) -> usize {
    let cells = list_of(row, "children");
    let is_counted = |cell: V<'_>| !is_mark(cell) || cell.at("span") == "rowspan";
    let counted = cells.iter().enumerate().filter(|(_, c)| is_counted(*c));
    let columns = counted.map(|(k, cell)| written_columns(cells, k, cell));
    cells.len().max(columns.sum())
}

fn table_of<'t>(pool: &'t Pool, groups: &[V<'t>], columns: usize) -> V<'t> {
    let columns = vec![json!({"type": "table_column"}); columns];
    let table = json!({"type": "table", "columns": columns, "children": []});
    frame(pool, V::Json(pool.json(table)), groups)
}

/// A table whose only cell has the content `items`.
pub(super) fn cell_table<'t>(pool: &'t Pool, items: &[Item<'t>]) -> V<'t> {
    let holders = [
        json!({"type": "table_cell", "header": false, "children": []}),
        json!({"type": "table_row", "children": []}),
        json!({"type": "table_body", "children": []}),
    ];
    let content = paragraph_of(pool, items);
    let body = holders.into_iter().fold(content, |content, holder| {
        frame(pool, V::Json(pool.json(holder)), &[content])
    });
    table_of(pool, &[body], 1)
}

/// What of `items`, the content of a cell, its source `back` does not hold. Of two equal nodes the one that `named` holds
/// is the missing one.
pub(super) fn missing_content<'t>(
    forms: &mut CellForms<'t>,
    items: &[Item<'t>],
    back: &[Item<'t>],
    named: &Named<'_>,
) -> Vec<NodeLoss<'t>> {
    let texts: Vec<_> = back
        .iter()
        .filter(|item| kind(item.node) == NodeKind::Text)
        .map(|item| value_of(item.node))
        .collect();
    let texts = texts.join("\n");
    let mut others: HashMap<String, VecDeque<usize>> = HashMap::new();
    let mut left = vec![false; back.len()];
    for (at, item) in back.iter().enumerate() {
        if kind(item.node) != NodeKind::Text {
            others.entry(key_of(item)).or_default().push_back(at);
            if let Some(left) = left.get_mut(at) {
                *left = true;
            }
        }
    }
    let is_named = |item: &&Item<'_>| item.from.iter().any(|node| named.any.contains(&id(*node)));
    let unnamed = items.iter().filter(|item| !is_named(item));
    let mut losses = Vec::new();
    let mut open = Vec::new();
    for item in unnamed.chain(items.iter().filter(is_named)) {
        if kind(item.node) == NodeKind::Text {
            losses.extend(missing_texts(item, &texts));
        } else if let Some(at) = others
            .get_mut(&key_of(item))
            .and_then(VecDeque::pop_front)
            .and_then(|at| left.get_mut(at))
        {
            *at = false;
        } else {
            open.push(item);
        }
    }
    let mut left: Vec<_> = back
        .iter()
        .zip(left)
        .filter_map(|(item, left)| left.then_some(item.node))
        .collect();
    for item in open {
        let is_changed = item.from.iter().any(|node| loses_field(*node, named));
        let at = left.iter().position(|other| {
            kind(*other) == kind(item.node) && (is_changed || is_inline_parent(*other))
        });
        let other = at.map(|at| left.remove(at));
        for &source in &item.from {
            losses.extend(missing_inside(forms, source, item.node, other, named));
        }
    }
    losses
}

/// Whether a report names a field of `node`, or of a node inside it, beside its content.
pub(super) fn loses_field(node: V<'_>, named: &Named<'_>) -> bool {
    let fields = named.fields.get(&id(node)).into_iter().flatten();
    fields
        .into_iter()
        .any(|field| !CONTENT_FIELDS.contains(&field.as_str()))
        || is_inline_parent(node)
            && list_of(node, "children")
                .iter()
                .any(|node| loses_field(node, named))
}

fn key_of(item: &Item<'_>) -> String {
    node_key(item.node, false)
}

pub(super) fn keys_of(items: &[Item<'_>]) -> String {
    items.iter().map(key_of).collect::<Vec<_>>().join(",")
}

fn missing_inside<'t>(
    forms: &mut CellForms<'t>,
    node: V<'t>,
    form: V<'t>,
    other: Option<V<'t>>,
    named: &Named<'_>,
) -> Vec<NodeLoss<'t>> {
    let whole = vec![NodeLoss { node, field: None }];
    let Some(other) = other else {
        return whole;
    };
    let mut lost = lost_fields(node, form, other, named);
    let hosted: Vec<_> = HOSTED
        .into_iter()
        .filter(|name| lost.remove(*name))
        .collect();
    let own = hosted.into_iter().map(|field| NodeLoss {
        node,
        field: Some(field),
    });
    let own: Vec<_> = own.collect();
    if is_qualified(node) && named.kept.is_copy(node, other) {
        return own;
    }
    if !lost.is_empty() {
        return whole;
    }
    // The report of its field says what differs.
    let whole = if !own.is_empty() || loses_field(node, named) {
        own.clone()
    } else {
        whole
    };
    if !is_inline_parent(node) || list_of(node, "children").is_empty() {
        return whole;
    }
    let (items, back) = (forms.inside(node), forms.inside(other));
    let inside = missing_content(forms, &items, &back, named);
    if inside.is_empty() {
        whole
    } else {
        own.into_iter().chain(inside).collect()
    }
}

/// The fields of `form`, the form of `node`, that `other` has otherwise, without its content and those that a report names.
/// A read node has more fields, as the number of a note.
fn lost_fields(node: V<'_>, form: V<'_>, other: V<'_>, named: &Named<'_>) -> BTreeSet<String> {
    let mut lost = BTreeSet::new();
    let mut compare = |name: &str| {
        if !matches!(name, "children" | "pos")
            && !CONTENT_FIELDS.contains(&name)
            && !named.loses(node, name)
            && !trees_equal(form.at(name), other.at(name))
        {
            lost.insert(name.to_string());
        }
    };
    form.each(&mut |name, _| compare(name));
    HOSTED.into_iter().for_each(compare);
    lost
}

fn missing_texts<'t>(item: &Item<'t>, texts: &str) -> Vec<NodeLoss<'t>> {
    let is_missing = |node: &V<'t>| {
        let value = value_of(*node).replace('\n', " ").replace('\0', "\u{fffd}");
        let value = value.trim_matches(is_blank);
        kind(*node) == NodeKind::Text && !value.is_empty() && !texts.contains(value)
    };
    let missing = item.from.iter().copied().filter(is_missing);
    missing
        .map(|node| NodeLoss {
            node,
            field: Some("value"),
        })
        .collect()
}
