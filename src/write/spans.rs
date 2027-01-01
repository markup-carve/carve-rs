//! C2-W-145: a span count that no mark cell covers, as an import or a bridge gives it (C2-A-093),
//! is written with the marks a parse reads back as that count. Marks the tree already holds stay.
//! The writer writes a copy of the tree with the marks added; a loss path is mapped back to the
//! supplied tree, and an added mark reports at its covering cell.

use super::hidden_losses::is_written_slot;
use super::located::loss_entry;
use super::node::{has, list as node_list, s};
use super::unhosted_fields::is_extension;
use crate::api::Entry;
use crate::ast::NodeKind;
use crate::shared_value::{Map, Value};
use crate::view::{Arr, V};
use crate::write::node::kind;
use std::collections::{HashMap, HashSet};

/// The marked copy in the form of the supplied tree. The importer's tree keeps its prepared projection; another tree is
/// written from its JSON, which every reader of a supplied tree with extensions or a layout takes.
pub(super) enum Marked {
    Imported(Value),
    Json(serde_json::Value),
}

/// The copy of the tree with the marks, and how its rows map back to the supplied ones.
pub(super) struct Spans {
    doc: Marked,
    /// The cells of each changed row of the copy, by the path of the row.
    rows: Vec<(String, Vec<Origin>)>,
    pub(super) lost: LostCounts,
}

/// What a cell of the copy stands for.
struct Origin {
    /// The path of its cell in the supplied tree. An added mark has that of the cell it belongs to.
    at: String,
    /// The count that gives an added mark.
    count: Option<&'static str>,
}

/// The columns a supplied `colspan` is written with at most (`written_colspan` of the spec's `limits.json`).
pub(crate) const WRITTEN_COLSPAN: usize = 1_000;

/// The paths of the cells whose counts the written table does not hold.
#[derive(Default)]
pub(super) struct LostCounts {
    /// Those whose row span has no spelling.
    rowspans: Vec<String>,
    /// Those whose `colspan` is above the limit.
    colspans: Vec<String>,
}

impl LostCounts {
    fn add_rowspan(&mut self, at: &str) {
        if !self.rowspans.iter().any(|known| known == at) {
            self.rowspans.push(at.to_string());
        }
    }

    pub(super) const fn is_empty(&self) -> bool {
        self.rowspans.is_empty() && self.colspans.is_empty()
    }

    /// The entries of the counts in the written slots of `doc` that `entries` does not name.
    pub(super) fn losses(&self, doc: V<'_>, entries: &[Entry]) -> Vec<Entry> {
        let named: HashSet<_> = entries.iter().filter_map(|e| e.path.as_deref()).collect();
        let lost = entries.iter().filter(|e| e.code == "structure-unspellable");
        let lost: HashSet<_> = lost.filter_map(|e| e.path.as_deref()).collect();
        let colspans = self.colspans.iter().map(|at| (at, "colspan"));
        let counts = colspans.chain(self.rowspans.iter().map(|at| (at, "rowspan")));
        let written = counts.filter(|(at, _)| is_written(doc, at, &lost));
        let paths = written.map(|(at, field)| (format!("{at}/{field}"), field));
        paths
            .filter(|(path, _)| !named.contains(path.as_str()))
            .map(|(path, field)| count_loss(path, field))
            .collect()
    }
}

/// The entry of the count `field` at `path`.
fn count_loss(path: String, field: &str) -> Entry {
    let message = format!("Carve source cannot spell field {field} of a table_cell node here");
    loss_entry("field-unspellable", message, path, None)
}

/// Whether the source holds the slots that `path` leads through. An extension is written as its fallback only where it is
/// one of `lost`.
fn is_written(doc: V<'_>, path: &str, lost: &HashSet<&str>) -> bool {
    let (mut node, mut above, mut rest) = (doc, 0, path);
    while let Some(slot) = rest.strip_prefix('/').and_then(|r| r.split('/').next()) {
        if node.is_object() && node.get("type").is_some() {
            let is_held = if is_extension(node) {
                let content = if has(node, "fallback") {
                    "fallback"
                } else {
                    "children"
                };
                slot == content && path.get(..above).is_some_and(|at| lost.contains(at))
            } else {
                is_written_slot(node, slot)
            };
            if !is_held {
                return false;
            }
        }
        let (step, below) = rest.split_at(slot.len() + 1);
        let Some(next) = node.lookup(step) else {
            return true;
        };
        (node, above, rest) = (next, above + step.len(), below);
    }
    true
}

/// A row span from above that holds a column: its cell path, the rows it still takes, and its width.
struct Pending {
    at: String,
    rows: i64,
    width: usize,
}

fn count(cell: V<'_>, field: &str) -> i64 {
    if let V::Node(crate::ast::Node::TableCell(cell)) = cell {
        let count = match field {
            "colspan" => cell.colspan,
            "rowspan" => cell.rowspan,
            _ => None,
        };
        return count.unwrap_or(1);
    }
    cell.get(field).and_then(V::as_i64).unwrap_or(1)
}

fn span_of(cell: Option<V<'_>>) -> Option<&str> {
    cell.and_then(|c| s(c, "span"))
}

fn mark(span: &str) -> Value {
    let mut cell = Map::with_capacity(4);
    cell.insert("children".into(), Value::Array(Vec::new()));
    cell.insert("header".into(), false.into());
    cell.insert("span".into(), span.into());
    cell.insert("type".into(), "table_cell".into());
    Value::Object(cell)
}

fn has_counts(table: V<'_>) -> bool {
    groups(table).any(|(_, group)| {
        rows(group).any(|(_, row)| {
            cells(row)
                .iter()
                .any(|c| count(c, "colspan") > 1 || count(c, "rowspan") > 1)
        })
    })
}

fn list(node: V<'_>) -> Arr<'_> {
    node_list(node, "children").unwrap_or_else(Arr::empty)
}

fn groups(table: V<'_>) -> impl Iterator<Item = (usize, V<'_>)> {
    list(table)
        .iter()
        .enumerate()
        .filter(|(_, g)| kind(*g) != NodeKind::Comment)
}

fn rows(group: V<'_>) -> impl Iterator<Item = (usize, V<'_>)> {
    list(group)
        .iter()
        .enumerate()
        .filter(|(_, r)| kind(*r) == NodeKind::TableRow)
}

fn cells(row: V<'_>) -> Arr<'_> {
    list(row)
}

#[derive(Default)]
struct GroupMarks {
    pending: Vec<Option<Pending>>,
}

/// A cell of a row with its marks: a cell of the supplied row by index, or an added mark.
enum Slot {
    Given(usize),
    /// A cell of the supplied row whose `colspan` is written as this lower count.
    Limited(usize, usize),
    Mark(&'static str),
}

/// The columns that a cell is written with.
struct Columns {
    written: usize,
    /// Those that no mark of the tree gives.
    missing: usize,
    is_limited: bool,
}

impl Columns {
    /// The columns of the cell at `k` of the row `given`. The limit holds back no mark that the tree has.
    fn of(given: Arr<'_>, k: usize, cell: V<'_>) -> Self {
        let colspan = usize::try_from(count(cell, "colspan").max(1)).unwrap_or(usize::MAX);
        if has(cell, "span") {
            // A mark takes no marks of its own, and its count is not written.
            return Self {
                written: colspan.min(WRITTEN_COLSPAN),
                missing: 0,
                is_limited: false,
            };
        }
        // The marks the tree holds behind the cell count toward its colspan; the rest are added.
        let is_mark = |n: &usize| span_of(given.get(k + n)) == Some("colspan");
        let held = 1 + (1..colspan).take_while(is_mark).count();
        let written = colspan.min(held.max(WRITTEN_COLSPAN));
        Self {
            written,
            missing: written - held,
            is_limited: written < colspan,
        }
    }
}

/// The columns that the cell at `k` of the row `given` is written with.
pub(super) fn written_columns(given: Arr<'_>, k: usize, cell: V<'_>) -> usize {
    Columns::of(given, k, cell).written
}

struct RowOut {
    cells: Vec<Slot>,
    from: Vec<String>,
    column: usize,
    added: bool,
}

impl GroupMarks {
    /// The cells of `row` with the marks of its counts, by the column counting of C2-B-172.
    fn row(
        &mut self,
        row: V<'_>,
        path: &str,
        lost: &mut LostCounts,
    ) -> Option<(Vec<Slot>, Vec<String>)> {
        let given = cells(row);
        let mut out = RowOut {
            cells: Vec::new(),
            from: Vec::new(),
            column: 0,
            added: false,
        };
        for (k, cell) in given.iter().enumerate() {
            self.take(&mut out, Some(cell), lost);
            let at = format!("{path}/children/{k}");
            let columns = Columns::of(given, k, cell);
            if columns.is_limited {
                lost.colspans.push(at.clone());
                out.cells.push(Slot::Limited(k, columns.written));
            } else {
                out.cells.push(Slot::Given(k));
            }
            out.from.push(at.clone());
            if span_of(Some(cell)) == Some("rowspan")
                && let Some(Some(held)) = self.pending.get_mut(out.column)
            {
                held.rows -= 1;
            }
            for _ in 0..columns.missing {
                out.cells.push(Slot::Mark("colspan"));
                out.from.push(at.clone());
            }
            out.added |= columns.missing > 0 || columns.is_limited;
            if count(cell, "rowspan") > 1 {
                if self.pending.len() <= out.column {
                    self.pending.resize_with(out.column + 1, || None);
                }
                if let Some(slot) = self.pending.get_mut(out.column) {
                    *slot = Some(Pending {
                        at,
                        rows: count(cell, "rowspan") - 1,
                        width: columns.written,
                    });
                }
            }
            out.column += 1 + columns.missing;
        }
        self.take(&mut out, None, lost);
        // A row span that no cell of this row reaches has no place in it.
        for held in self.pending.iter_mut().skip(out.column).flatten() {
            if held.rows > 0 {
                held.rows -= 1;
                lost.add_rowspan(&held.at);
            }
        }
        out.added.then_some((out.cells, out.from))
    }

    /// The marks of the row spans from above at the column, before the cell `next` of the row.
    /// A `^` that the tree holds there is the mark of its row, so none is added.
    fn take(&mut self, out: &mut RowOut, next: Option<V<'_>>, lost: &mut LostCounts) {
        while let Some(Some(held)) = self.pending.get_mut(out.column) {
            if held.rows <= 0 || span_of(next) == Some("rowspan") {
                break;
            }
            // A `^` below a cell of more than one column joins nothing, so that row span stays unspelled.
            if held.width == 1 {
                out.cells.push(Slot::Mark("rowspan"));
                out.from.push(held.at.clone());
                out.added = true;
            } else {
                lost.add_rowspan(&held.at);
            }
            held.rows -= 1;
            out.column += held.width;
        }
    }

    fn finish(&self, lost: &mut LostCounts) {
        // A row span that reaches past the last row of its group has no row for its marks.
        for held in self.pending.iter().flatten() {
            if held.rows > 0 {
                lost.add_rowspan(&held.at);
            }
        }
    }
}

/// A table below a cell or a caption is written as text (`flatten.rs`), so it takes no marks.
fn is_slot(node: V<'_>) -> bool {
    matches!(kind(node), NodeKind::TableCell | NodeKind::Caption)
}

const fn nests(value: &Value) -> bool {
    matches!(value, Value::Object(_) | Value::Array(_))
}

/// The tree `node` as a value the writer reads through its prepared projection.
fn copy_of(node: V<'_>) -> Value {
    match node {
        V::Imp(value) => value.clone(),
        _ => node.to_value().into(),
    }
}

/// The copy of `cell` with the `colspan` it is written with.
fn limited(cell: V<'_>, columns: usize) -> Value {
    let mut copy = copy_of(cell);
    if let Value::Object(fields) = &mut copy {
        fields.insert("colspan".into(), columns.into());
    }
    copy
}

/// What the cells `slots` of a row stand for, by the paths `from` of their cells.
fn origins_of(slots: &[Slot], from: Vec<String>) -> Vec<Origin> {
    let origin = |(at, slot): (String, &Slot)| {
        let count = match slot {
            Slot::Mark(span) => Some(*span),
            Slot::Given(_) | Slot::Limited(..) => None,
        };
        Origin { at, count }
    };
    from.into_iter().zip(slots).map(origin).collect()
}

fn mark_tables(
    node: &mut Value,
    path: &mut String,
    rows_out: &mut Vec<(String, Vec<Origin>)>,
    lost: &mut LostCounts,
) {
    if kind(V::Imp(node)) == NodeKind::Table && has_counts(V::Imp(node)) {
        let mut changes = Vec::new();
        for (g, group) in groups(V::Imp(node)) {
            let mut marks = GroupMarks::default();
            for (r, row) in rows(group) {
                let row_path = format!("{path}/children/{g}/children/{r}");
                if let Some((slots, from)) = marks.row(row, &row_path, lost) {
                    let given = cells(row);
                    let cells: Vec<Value> = slots
                        .iter()
                        .map(|slot| match slot {
                            Slot::Given(k) => given.get(*k).map_or(Value::Null, copy_of),
                            Slot::Limited(k, columns) => {
                                given.get(*k).map_or(Value::Null, |c| limited(c, *columns))
                            }
                            Slot::Mark(span) => mark(span),
                        })
                        .collect();
                    changes.push((g, r, cells, row_path, origins_of(&slots, from)));
                }
            }
            marks.finish(lost);
        }
        for (g, r, cells, row_path, from) in changes {
            if let Some(slot) = node.pointer_mut(&format!("/children/{g}/children/{r}/children")) {
                *slot = Value::Array(cells);
            }
            rows_out.push((row_path, from));
        }
    }
    if is_slot(V::Imp(node)) {
        return;
    }
    let base = path.len();
    match node {
        Value::Object(map) => {
            for (key, value) in map.iter_mut().filter(|(_, value)| nests(value)) {
                path.push('/');
                path.push_str(key);
                mark_tables(value, path, rows_out, lost);
                path.truncate(base);
            }
        }
        Value::Array(items) => {
            for (k, value) in items.iter_mut().enumerate().filter(|(_, v)| nests(v)) {
                path.push('/');
                path.push_str(&k.to_string());
                mark_tables(value, path, rows_out, lost);
                path.truncate(base);
            }
        }
        _ => {}
    }
}

/// A slot of a row: a cell of the row by index, or a mark with the pointer of its covering cell.
pub(crate) enum RowSlot {
    Cell(usize),
    /// A cell whose `colspan` is above the limit, so that its marks do not give the count.
    Limited(usize),
    Mark(&'static str, String),
}

/// The slots of a row with its group and row index.
pub(crate) type PlacedRow = (usize, usize, Vec<RowSlot>);

/// The slots of each row of a JSON `table` with the marks of C2-W-145, by group and row index,
/// and the pointers of the cells whose row span has no spelling.
pub(crate) fn table_slots(table: V<'_>) -> (Vec<PlacedRow>, Vec<String>) {
    let mut out = Vec::new();
    let mut lost = LostCounts::default();
    for (g, group) in groups(table) {
        let mut marks = GroupMarks::default();
        for (r, row) in rows(group) {
            let slots = match marks.row(row, &format!("/children/{g}/children/{r}"), &mut lost) {
                Some((slots, from)) => slots
                    .into_iter()
                    .zip(from)
                    .map(|(slot, at)| match slot {
                        Slot::Given(k) => RowSlot::Cell(k),
                        Slot::Limited(k, _) => RowSlot::Limited(k),
                        Slot::Mark(span) => RowSlot::Mark(span, at),
                    })
                    .collect(),
                None => (0..cells(row).len()).map(RowSlot::Cell).collect(),
            };
            out.push((g, r, slots));
        }
        marks.finish(&mut lost);
    }
    (out, lost.rowspans)
}

/// Whether a table of the tree gets a mark or has a row span without one: what [`mark_tables`]
/// decides, read off the tree without copying it. A parsed tree holds its marks, so its copy would
/// change nothing (carve#6485).
fn needs_marks(root: V<'_>) -> bool {
    let mut open = vec![root];
    while let Some(node) = open.pop() {
        if kind(node) == NodeKind::Table && has_counts(node) && table_needs_marks(node) {
            return true;
        }
        if let Some(items) = node.as_array() {
            open.extend(items.iter().filter(|item| item.is_container()));
        } else if node.is_object() && !is_slot(node) {
            // A typed node's other views (positions, attrs, markers, scalars) hold no node.
            let typed = matches!(node, V::Node(_));
            node.each(&mut |_, value| {
                let holds = !typed || matches!(value, V::Node(_) | V::Nodes(_) | V::Json(_));
                if holds && value.is_container() {
                    open.push(value);
                }
            });
        }
    }
    false
}

fn table_needs_marks(table: V<'_>) -> bool {
    let mut lost = LostCounts::default();
    for (_, group) in groups(table) {
        let mut marks = GroupMarks::default();
        for (_, row) in rows(group) {
            if marks.row(row, "", &mut lost).is_some() {
                return true;
            }
        }
        marks.finish(&mut lost);
    }
    !lost.is_empty()
}

/// The tree with the marks of C2-W-145, or `None` where no count lacks them. `counts` is
/// [`has_any_counts`] of `doc` where the caller already knows it.
pub(super) fn add(doc: V<'_>, counts: Option<bool>) -> Option<Spans> {
    if !counts.unwrap_or_else(|| has_any_counts(doc)) || !needs_marks(doc) {
        return None;
    }
    let mut copy = copy_of(doc);
    let mut rows_out = Vec::new();
    let mut lost = LostCounts::default();
    mark_tables(&mut copy, &mut String::new(), &mut rows_out, &mut lost);
    let copy = if matches!(doc, V::Imp(_)) {
        copy.prepare_projection();
        Marked::Imported(copy)
    } else {
        Marked::Json(V::Imp(&copy).to_value())
    };
    rows_out.sort_by_key(|(row, _)| std::cmp::Reverse(row.len()));
    (!rows_out.is_empty() || !lost.is_empty()).then_some(Spans {
        doc: copy,
        rows: rows_out,
        lost,
    })
}

fn has_any_counts(node: V<'_>) -> bool {
    if let V::Json(value) = node {
        return json_has_counts(value);
    }
    // A typed node's other views (positions, attrs, markers, scalars) hold no node.
    if let V::Node(n) = node {
        if let crate::ast::Node::TableCell(cell) = n
            && (cell.colspan.unwrap_or(1) > 1 || cell.rowspan.unwrap_or(1) > 1)
        {
            return true;
        }
        // A table cell cannot occur below inline content. Avoid visiting every
        // span of ordinary prose when checking whether table marks are needed.
        if crate::write::node::is_inline_parent(node) {
            return false;
        }
        let mut found = false;
        node.each(&mut |_, value| {
            found = found
                || (matches!(value, V::Node(_) | V::Nodes(_) | V::Json(_))
                    && has_any_counts(value));
        });
        return found;
    }
    if let Some(items) = node.as_array() {
        return items.iter().any(has_any_counts);
    }
    if !node.is_object() {
        return false;
    }
    let counted = |field| node.get(field).and_then(V::as_i64).unwrap_or(1) > 1;
    if kind(node) == NodeKind::TableCell && (counted("colspan") || counted("rowspan")) {
        return true;
    }
    let mut found = false;
    node.each(&mut |_, value| found = found || has_any_counts(value));
    found
}

/// [`has_any_counts`] of a JSON value, walked without the view.
pub(super) fn json_has_counts(value: &serde_json::Value) -> bool {
    crate::view::json_any(
        value,
        &|(cell, counted): &mut (bool, bool), key, v| match key {
            "type" => *cell = v.as_str() == Some("table_cell"),
            "colspan" | "rowspan" => *counted |= v.as_i64().unwrap_or(1) > 1,
            _ => {}
        },
        &|(cell, counted)| *cell && *counted,
    )
}

impl Marked {
    pub(super) const fn doc(&self) -> V<'_> {
        match self {
            Self::Imported(value) => V::Imp(value),
            Self::Json(value) => V::Json(value),
        }
    }
}

impl Spans {
    pub(super) const fn doc(&self) -> V<'_> {
        self.doc.doc()
    }

    /// The path in the supplied tree of a path of the copy: a cell behind an added mark moves back,
    /// and an added mark names its covering cell.
    pub(super) fn remap(&self, path: &str) -> String {
        // A table in a cell: the inner row first, then the row around it.
        let mut out = path.to_string();
        for (row, from) in &self.rows {
            let Some(rest) = out
                .strip_prefix(row.as_str())
                .and_then(|r| r.strip_prefix("/children/"))
            else {
                continue;
            };
            let (index, tail) = rest.split_once('/').map_or((rest, ""), |(i, t)| (i, t));
            let Some(orig) = index.parse::<usize>().ok().and_then(|k| from.get(k)) else {
                continue;
            };
            out = if tail.is_empty() {
                orig.at.clone()
            } else {
                format!("{}/{tail}", orig.at)
            };
        }
        out
    }

    /// The entries of the copy at their places in the supplied tree. The loss of an added mark is one of the count that
    /// gives it, which has one entry for all of its marks.
    pub(super) fn remapped(&self, entries: Vec<Entry>) -> Vec<Entry> {
        let rows: HashMap<_, _> = self.rows.iter().map(|(row, from)| (&**row, from)).collect();
        let count_of = |path: &str| {
            let mark = path.strip_suffix("/span").unwrap_or(path);
            let (row, at) = mark.rsplit_once("/children/")?;
            let origin = rows.get(row)?.get(at.parse::<usize>().ok()?)?;
            Some((&origin.at, origin.count?))
        };
        let mut lost = HashSet::new();
        let entries = entries.into_iter().filter_map(|mut entry| {
            let Some(path) = &entry.path else {
                return Some(entry);
            };
            let Some((at, field)) = count_of(path) else {
                entry.path = Some(self.remap(path));
                return Some(entry);
            };
            let path = format!("{at}/{field}");
            lost.insert(path.clone()).then(|| count_loss(path, field))
        });
        entries.collect()
    }
}
