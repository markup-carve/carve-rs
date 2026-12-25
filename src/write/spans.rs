//! C2-W-145: a span count that no mark cell covers, as an import or a bridge gives it (C2-A-093),
//! is written with the marks a parse reads back as that count. Marks the tree already holds stay.
//! The writer writes a copy of the tree with the marks added; a loss path is mapped back to the
//! supplied tree, and an added mark reports at its covering cell.

use super::node::{has, list as node_list, s};
use crate::ast::NodeKind;
use crate::shared_value::{Map, Value};
use crate::view::{Arr, V};
use crate::write::node::kind;

/// The marked copy in the form of the supplied tree. The importer's tree keeps its prepared projection; another tree is
/// written from its JSON, which every reader of a supplied tree with extensions or a layout takes.
pub(super) enum Marked {
    Imported(Value),
    Json(serde_json::Value),
}

/// The copy of the tree with the marks, and how its rows map back to the supplied ones.
pub(super) struct Spans {
    doc: Marked,
    /// For each changed row, by its path: the path in the supplied tree of each cell of the copy.
    rows: Vec<(String, Vec<String>)>,
    /// The paths of the cells whose row span has no spelling.
    pub(super) unspelled: Vec<String>,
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
    Mark(&'static str),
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
        unspelled: &mut Vec<String>,
    ) -> Option<(Vec<Slot>, Vec<String>)> {
        let given = cells(row);
        let mut out = RowOut {
            cells: Vec::new(),
            from: Vec::new(),
            column: 0,
            added: false,
        };
        for (k, cell) in given.iter().enumerate() {
            self.take(&mut out, Some(cell), unspelled);
            let at = format!("{path}/children/{k}");
            out.cells.push(Slot::Given(k));
            out.from.push(at.clone());
            if span_of(Some(cell)) == Some("rowspan")
                && let Some(Some(held)) = self.pending.get_mut(out.column)
            {
                held.rows -= 1;
            }
            let colspan = usize::try_from(count(cell, "colspan").max(1)).unwrap_or(1);
            // The marks the tree holds behind the cell count toward its colspan; the rest are added.
            let held = if has(cell, "span") {
                colspan - 1
            } else {
                (1..colspan)
                    .take_while(|n| span_of(given.get(k + n)) == Some("colspan"))
                    .count()
            };
            let missing = colspan - 1 - held;
            for _ in 0..missing {
                out.cells.push(Slot::Mark("colspan"));
                out.from.push(at.clone());
            }
            out.added |= missing > 0;
            if count(cell, "rowspan") > 1 {
                if self.pending.len() <= out.column {
                    self.pending.resize_with(out.column + 1, || None);
                }
                if let Some(slot) = self.pending.get_mut(out.column) {
                    *slot = Some(Pending {
                        at,
                        rows: count(cell, "rowspan") - 1,
                        width: colspan,
                    });
                }
            }
            out.column += 1 + missing;
        }
        self.take(&mut out, None, unspelled);
        // A row span that no cell of this row reaches has no place in it.
        for held in self.pending.iter_mut().skip(out.column).flatten() {
            if held.rows > 0 {
                held.rows -= 1;
                if !unspelled.contains(&held.at) {
                    unspelled.push(held.at.clone());
                }
            }
        }
        out.added.then_some((out.cells, out.from))
    }

    /// The marks of the row spans from above at the column, before the cell `next` of the row.
    /// A `^` that the tree holds there is the mark of its row, so none is added.
    fn take(&mut self, out: &mut RowOut, next: Option<V<'_>>, unspelled: &mut Vec<String>) {
        while let Some(Some(held)) = self.pending.get_mut(out.column) {
            if held.rows <= 0 || span_of(next) == Some("rowspan") {
                break;
            }
            // A `^` below a cell of more than one column joins nothing, so that row span stays unspelled.
            if held.width == 1 {
                out.cells.push(Slot::Mark("rowspan"));
                out.from.push(held.at.clone());
                out.added = true;
            } else if !unspelled.contains(&held.at) {
                unspelled.push(held.at.clone());
            }
            held.rows -= 1;
            out.column += held.width;
        }
    }

    fn finish(&self, unspelled: &mut Vec<String>) {
        // A row span that reaches past the last row of its group has no row for its marks.
        for held in self.pending.iter().flatten() {
            if held.rows > 0 && !unspelled.contains(&held.at) {
                unspelled.push(held.at.clone());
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

fn mark_tables(
    node: &mut Value,
    path: &mut String,
    rows_out: &mut Vec<(String, Vec<String>)>,
    unspelled: &mut Vec<String>,
) {
    if kind(V::Imp(node)) == NodeKind::Table && has_counts(V::Imp(node)) {
        let mut changes = Vec::new();
        for (g, group) in groups(V::Imp(node)) {
            let mut marks = GroupMarks::default();
            for (r, row) in rows(group) {
                let row_path = format!("{path}/children/{g}/children/{r}");
                if let Some((slots, from)) = marks.row(row, &row_path, unspelled) {
                    let given = cells(row);
                    let cells: Vec<Value> = slots
                        .iter()
                        .map(|slot| match slot {
                            Slot::Given(k) => given.get(*k).map_or(Value::Null, copy_of),
                            Slot::Mark(span) => mark(span),
                        })
                        .collect();
                    changes.push((g, r, cells, row_path, from));
                }
            }
            marks.finish(unspelled);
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
                mark_tables(value, path, rows_out, unspelled);
                path.truncate(base);
            }
        }
        Value::Array(items) => {
            for (k, value) in items.iter_mut().enumerate().filter(|(_, v)| nests(v)) {
                path.push('/');
                path.push_str(&k.to_string());
                mark_tables(value, path, rows_out, unspelled);
                path.truncate(base);
            }
        }
        _ => {}
    }
}

/// A slot of a row: a cell of the row by index, or a mark with the pointer of its covering cell.
pub(crate) enum RowSlot {
    Cell(usize),
    Mark(&'static str, String),
}

/// The slots of a row with its group and row index.
pub(crate) type PlacedRow = (usize, usize, Vec<RowSlot>);

/// The slots of each row of a JSON `table` with the marks of C2-W-145, by group and row index,
/// and the pointers of the cells whose row span has no spelling.
pub(crate) fn table_slots(table: V<'_>) -> (Vec<PlacedRow>, Vec<String>) {
    let mut out = Vec::new();
    let mut unspelled = Vec::new();
    for (g, group) in groups(table) {
        let mut marks = GroupMarks::default();
        for (r, row) in rows(group) {
            let slots = match marks.row(row, &format!("/children/{g}/children/{r}"), &mut unspelled)
            {
                Some((slots, from)) => slots
                    .into_iter()
                    .zip(from)
                    .map(|(slot, at)| match slot {
                        Slot::Given(k) => RowSlot::Cell(k),
                        Slot::Mark(span) => RowSlot::Mark(span, at),
                    })
                    .collect(),
                None => (0..cells(row).len()).map(RowSlot::Cell).collect(),
            };
            out.push((g, r, slots));
        }
        marks.finish(&mut unspelled);
    }
    (out, unspelled)
}

/// Whether a table of the tree gets a mark or has a row span without one: what [`mark_tables`]
/// decides, read off the tree without copying it. A parsed tree holds its marks, so its copy would
/// change nothing (carve#6485).
fn needs_marks(node: V<'_>) -> bool {
    if kind(node) == NodeKind::Table && has_counts(node) && table_needs_marks(node) {
        return true;
    }
    if let Some(items) = node.as_array() {
        return items.iter().any(needs_marks);
    }
    if !node.is_object() || is_slot(node) {
        return false;
    }
    // A typed node's other views (positions, attrs, markers, scalars) hold no node.
    let typed = matches!(node, V::Node(_));
    let mut found = false;
    node.each(&mut |_, value| {
        found = found
            || ((!typed || matches!(value, V::Node(_) | V::Nodes(_) | V::Json(_)))
                && needs_marks(value));
    });
    found
}

fn table_needs_marks(table: V<'_>) -> bool {
    let mut unspelled = Vec::new();
    for (_, group) in groups(table) {
        let mut marks = GroupMarks::default();
        for (_, row) in rows(group) {
            if marks.row(row, "", &mut unspelled).is_some() {
                return true;
            }
        }
        marks.finish(&mut unspelled);
    }
    !unspelled.is_empty()
}

/// The tree with the marks of C2-W-145, or `None` where no count lacks them. `counts` is
/// [`has_any_counts`] of `doc` where the caller already knows it.
pub(super) fn add(doc: V<'_>, counts: Option<bool>) -> Option<Spans> {
    if !counts.unwrap_or_else(|| has_any_counts(doc)) || !needs_marks(doc) {
        return None;
    }
    let mut copy = copy_of(doc);
    let mut rows_out = Vec::new();
    let mut unspelled = Vec::new();
    mark_tables(&mut copy, &mut String::new(), &mut rows_out, &mut unspelled);
    let copy = if matches!(doc, V::Imp(_)) {
        copy.prepare_projection();
        Marked::Imported(copy)
    } else {
        Marked::Json(V::Imp(&copy).to_value())
    };
    rows_out.sort_by_key(|(row, _)| std::cmp::Reverse(row.len()));
    (!rows_out.is_empty() || !unspelled.is_empty()).then_some(Spans {
        doc: copy,
        rows: rows_out,
        unspelled,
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
                orig.clone()
            } else {
                format!("{orig}/{tail}")
            };
        }
        out
    }
}
