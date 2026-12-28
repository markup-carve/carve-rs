//! The columns of editor tables, counted by range: no `colspan` sets the number of cells or columns that a load or a
//! save builds (C2-W-145).

use super::kit::{array, attrs_of, carve_of, span_count, text, typed};
use super::to_tree::Node;
use super::to_tree_helpers::mark_cell;
use crate::write::WRITTEN_COLSPAN;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// The columns `start..end` of the rows before `until`.
struct Range {
    start: u64,
    end: u64,
    until: u64,
}

/// The columns that row spans take from the rows below them. A row asks for and takes columns from left to right.
#[derive(Default)]
pub(super) struct RowSpans {
    /// The ranges that reach the current row, by first column; they can overlap.
    open: Vec<Range>,
    /// The ranges of the current row.
    added: Vec<Range>,
    row: u64,
    at: usize,
}

impl RowSpans {
    /// The first column from `column` that no span from above takes.
    pub(super) fn free(&mut self, mut column: u64) -> u64 {
        while let Some(range) = self.open.get(self.at).filter(|r| r.start <= column) {
            column = column.max(range.end);
            self.at += 1;
        }
        column
    }

    /// Takes `size` from `column` on for a cell of the current row.
    pub(super) fn take(&mut self, column: u64, size: Size) {
        if size.rows > 1 {
            self.added.push(Range {
                start: column,
                end: column.saturating_add(size.columns),
                until: self.row.saturating_add(size.rows),
            });
        }
    }

    pub(super) fn next_row(&mut self) {
        self.row += 1;
        self.at = 0;
        self.open.retain(|range| range.until > self.row);
        if !self.added.is_empty() {
            self.open.append(&mut self.added);
            self.open.sort_by_key(|range| range.start);
        }
    }

    /// The column behind the last one that a span from above takes.
    fn end(&self) -> u64 {
        self.open.iter().map(|range| range.end).max().unwrap_or(0)
    }
}

/// The span counts of a cell; `[columns, rows]` in a [`LoadedRow`].
#[derive(Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(from = "(u64, u64)", into = "(u64, u64)")]
pub(super) struct Size {
    pub(super) columns: u64,
    pub(super) rows: u64,
}

impl From<(u64, u64)> for Size {
    fn from((columns, rows): (u64, u64)) -> Self {
        Self { columns, rows }
    }
}

impl From<Size> for (u64, u64) {
    fn from(size: Size) -> Self {
        (size.columns, size.rows)
    }
}

impl Size {
    /// The size of an editor cell. The `colspan` of a padding cell only fills up its row, and column commands change it.
    pub(super) fn of(cell: &Node) -> Self {
        let attrs = cell.get("attrs");
        let count = |key| span_count(attrs.and_then(|attrs| attrs.get(key)));
        let is_padding = carve_value(cell, "$padColumns").is_some();
        Self {
            columns: if is_padding { 1 } else { count("colspan") },
            rows: count("rowspan"),
        }
    }

    pub(super) const fn is_above_limit(self) -> bool {
        self.columns > WRITTEN_COLSPAN as u64
    }

    /// The size as it is written; loaded marks give the cell `marked` columns.
    pub(super) fn written(self, marked: Option<&u64>) -> Self {
        let limit = marked.map_or(WRITTEN_COLSPAN as u64, |m| (*m).max(WRITTEN_COLSPAN as u64));
        Self {
            columns: self.columns.min(limit),
            ..self
        }
    }
}

/// A key of the `carve` attribute of an editor node.
pub(super) fn carve_value<'a>(pm: &'a Node, key: &str) -> Option<&'a Value> {
    pm.get("attrs")?.get("carve")?.get(key)
}

/// The width of each row, row spans from above included.
fn widths(rows: &[Vec<Size>]) -> Vec<u64> {
    let mut spans = RowSpans::default();
    rows.iter()
        .map(|sizes| {
            let mut column = 0;
            for size in sizes {
                column = spans.free(column);
                spans.take(column, *size);
                column = column.saturating_add(size.columns);
            }
            let width = column.max(spans.end());
            spans.next_row();
            width
        })
        .collect()
}

fn children<'a>(node: &'a Node, key: &str) -> impl Iterator<Item = &'a Node> {
    let items = node
        .get(key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten();
    items.filter_map(Value::as_object)
}

/// Fills up the short rows, since `ProseMirror` tables are rectangular. The way back drops the cells while empty. The
/// columns that are never written share the last cell of a row.
pub(super) fn pad_rows(rows: &mut [Node]) {
    let sizes: Vec<Vec<Size>> = rows
        .iter()
        .map(|row| children(row, "content").map(Size::of).collect())
        .collect();
    let given = widths(&sizes);
    let written = if sizes.iter().flatten().any(|size| size.is_above_limit()) {
        let limited: Vec<Vec<Size>> = rows
            .iter()
            .zip(&sizes)
            .map(|(row, sizes)| {
                let loaded = row.get("attrs").and_then(|attrs| attrs.get("carve"));
                let loaded = loaded.and_then(|carve| LoadedRow::deserialize(carve).ok());
                let marked = loaded.map(|row| row.columns()).unwrap_or_default();
                let sizes = sizes.iter().enumerate();
                sizes.map(|(at, s)| s.written(marked.get(at))).collect()
            })
            .collect();
        widths(&limited)
    } else {
        given.clone()
    };
    let widest = given.iter().copied().max().unwrap_or(0);
    let widest_written = written.iter().copied().max().unwrap_or(0);
    for ((row, given), written) in rows.iter_mut().zip(given).zip(written) {
        let missing = widest - given;
        let Some(cells) = row.get_mut("content").and_then(Value::as_array_mut) else {
            continue;
        };
        if missing == 0 {
            continue;
        }
        let length = missing.min(widest_written - written).max(1);
        cells.extend((1..length).map(|_| padding(1)));
        cells.push(padding(missing - length + 1));
    }
}

/// An empty cell in place of `columns` columns that the row does not have.
fn padding(columns: u64) -> Value {
    let mut carve = Map::new();
    carve.insert("$pad".into(), true.into());
    let mut attrs = Map::new();
    if columns > 1 {
        carve.insert("$padColumns".into(), columns.into());
        attrs.insert("colspan".into(), columns.into());
    }
    attrs.insert("carve".into(), carve.into());
    let mut cell = typed("tableCell");
    cell.insert("attrs".into(), attrs.into());
    cell.insert("content".into(), array(vec![typed("paragraph")]));
    cell.into()
}

/// How a table of the tree gives its spans.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SpanKind {
    /// Counts without mark cells: an imported span (C2-A-093), which saves back without marks.
    Bare,
    /// Mark cells beside a `colspan` above the limit. The limit is for counts that no mark gives, so the marks are kept.
    WideMarks,
    /// No spans, or mark cells that a save makes again from the counts.
    Plain,
}

impl SpanKind {
    pub(super) fn of(table: &Node) -> Self {
        let (mut has_marks, mut has_counts, mut is_wide) = (false, false, false);
        for section in children(table, "children") {
            for row in children(section, "children") {
                for cell in children(row, "children") {
                    let count = |key| cell.get(key).and_then(Value::as_f64).unwrap_or(1.0);
                    has_marks |= cell.contains_key("span");
                    has_counts |= count("colspan") > 1.0 || count("rowspan") > 1.0;
                    is_wide |= span_count(cell.get("colspan")) > WRITTEN_COLSPAN as u64;
                }
            }
        }
        match (has_marks, has_counts, is_wide) {
            (true, _, true) => Self::WideMarks,
            (false, true, _) => Self::Bare,
            _ => Self::Plain,
        }
    }
}

/// What a cell of a loaded row was: null for its own content, or a mark.
#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Mark {
    Colspan,
    Rowspan,
}

impl Mark {
    /// The mark cell of the tree.
    pub(super) fn cell(self) -> Node {
        mark_cell(match self {
            Self::Colspan => "colspan",
            Self::Rowspan => "rowspan",
        })
    }
}

/// The marks of a loaded row, with what tells whether they are still up to date. The keys are those of the Tiptap kit.
#[derive(Deserialize, Serialize)]
pub(super) struct LoadedRow {
    #[serde(rename = "$rowIndex")]
    pub(super) index: usize,
    #[serde(rename = "$spanCounts")]
    pub(super) sizes: Vec<Size>,
    #[serde(rename = "$spanHeaders")]
    pub(super) headers: Vec<bool>,
    #[serde(
        rename = "$spanPattern",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub(super) pattern: Option<Vec<Option<Mark>>>,
    #[serde(
        rename = "$bareSpans",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    bare: Option<bool>,
}

/// The rows of a loaded table whose marks a [`LoadedRow`] holds.
#[derive(Deserialize, Serialize)]
pub(super) struct LoadedTable {
    #[serde(rename = "$rowCount")]
    pub(super) count: usize,
    #[serde(rename = "$rowSections")]
    pub(super) sections: Vec<usize>,
}

impl LoadedTable {
    /// The record of the editor rows `rows`.
    pub(super) fn record(rows: &[Node]) -> Self {
        let section = |row| usize::deserialize(carve_value(row, "$section")?).ok();
        Self {
            count: rows.len(),
            sections: rows.iter().filter_map(section).collect(),
        }
    }
}

impl LoadedRow {
    /// The record of the tree row `row` as the row `index` with the editor cells `content`, which get their index.
    pub(super) fn record(row: &Node, index: usize, content: &mut [Node]) -> Self {
        let pattern: Vec<Option<Mark>> = children(row, "children")
            .map(|cell| Mark::deserialize(cell.get("span")?).ok())
            .collect();
        for (at, cell) in content.iter_mut().enumerate() {
            let mut fields = carve_of(cell);
            fields.insert("$cellIndex".into(), at.into());
            let mut attrs = attrs_of(cell);
            attrs.insert("carve".into(), fields.into());
            cell.insert("attrs".into(), attrs.into());
        }
        let is_bare = pattern.len() == content.len();
        Self {
            index,
            sizes: content.iter().map(Size::of).collect(),
            headers: content.iter().map(is_header).collect(),
            pattern: (!is_bare).then_some(pattern),
            bare: is_bare.then_some(true),
        }
    }

    /// The columns that the marks give each cell.
    pub(super) fn columns(&self) -> Vec<u64> {
        let mut columns = Vec::new();
        let mut is_run = false;
        for mark in self.pattern.iter().flatten() {
            match (mark, columns.last_mut()) {
                (Some(Mark::Colspan), Some(last)) if is_run => *last += 1,
                (Some(_), _) => is_run = false,
                (None, _) => {
                    columns.push(1);
                    is_run = true;
                }
            }
        }
        columns
    }
}

pub(super) fn is_header(cell: &Node) -> bool {
    text(cell, "type") == Some("tableHeader")
}
