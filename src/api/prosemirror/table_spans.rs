//! The spans of an editor table on their way to the tree: counts, and the mark cells they cover (C2-B-172 to C2-B-174).

use super::kit::typed;
use super::table_columns::{LoadedRow, LoadedTable, Mark, RowSpans, Size, carve_value, is_header};
use super::to_tree::Node;
use super::to_tree_helpers::Row;
use serde::Deserialize;
use serde_json::Value;

/// Saves the rows of a table in order. A `colspan` takes at most the columns it is written with (C2-W-145), and the tree
/// keeps its count, so the writer reports the rest.
pub(super) struct TableSpans<'a> {
    rows: &'a [Row],
    /// The columns that loaded marks give each cell, by row; empty where they give none.
    marked: Vec<Vec<u64>>,
    has_limited: bool,
    /// Whether no row gets marks. The marks of a row could not line up beside a cell that has none for its count.
    is_counts_only: bool,
    is_imported: bool,
    /// The records of the rows while the rows so far are the loaded ones.
    loaded: Option<Vec<LoadedRow>>,
    taken: RowSpans,
    index: usize,
    group_end: usize,
    cells: Vec<Node>,
    saved: usize,
    column: u64,
    width: u64,
}

impl<'a> TableSpans<'a> {
    pub(super) fn new(rows: &'a [Row], table: &Node, is_imported: bool) -> Self {
        let mut out = Self {
            rows,
            marked: Vec::new(),
            has_limited: false,
            is_counts_only: false,
            is_imported,
            loaded: None,
            taken: RowSpans::default(),
            index: 0,
            group_end: 0,
            cells: Vec::new(),
            saved: 0,
            column: 0,
            width: 0,
        };
        let mut cells = rows.iter().flat_map(|row| &row.cells);
        if cells.any(|cell| Size::of(cell).is_above_limit()) {
            out.limit(table);
        }
        out
    }

    /// Finds the counts above the limit. Loaded marks give a count of any size while no span of the table changed.
    fn limit(&mut self, table: &Node) {
        let rows = self.rows;
        let loaded = loaded_rows(rows, table);
        let is_each = |is_same: fn(&Row, &LoadedRow) -> bool| {
            let mut pairs = rows.iter().zip(loaded.iter().flatten());
            loaded.is_some() && pairs.all(|(row, loaded)| is_same(row, loaded))
        };
        let is_unchanged = is_each(has_loaded_cells);
        if is_each(has_loaded_sizes) {
            self.marked = loaded.iter().flatten().map(LoadedRow::columns).collect();
        }
        self.has_limited = self.rows.iter().enumerate().any(|(index, row)| {
            let mut cells = row.cells.iter().enumerate();
            cells.any(|(at, cell)| {
                let size = Size::of(cell);
                size != self.written(size, index, at)
            })
        });
        self.is_counts_only = self.has_limited && !is_unchanged;
        if self.is_counts_only {
            self.marked.clear();
        } else {
            self.loaded = loaded;
        }
    }

    fn written(&self, size: Size, row: usize, at: usize) -> Size {
        size.written(self.marked.get(row).and_then(|marked| marked.get(at)))
    }

    /// Starts the row at `index`.
    pub(super) fn start_row(&mut self, index: usize) {
        let rest = self.rows.get(index..).unwrap_or_default();
        if index == self.group_end {
            let section = rest.first().map(|row| row.section);
            let group = rest.iter().take_while(|row| Some(row.section) == section);
            self.group_end = index + group.count();
            self.taken = RowSpans::default();
        }
        let is_same = |loaded: &Vec<LoadedRow>| {
            let pair = rest.first().zip(loaded.get(index));
            pair.is_some_and(|(row, loaded)| has_loaded_cells(row, loaded))
        };
        self.loaded = self.loaded.take().filter(is_same);
        self.index = index;
        self.saved = 0;
        self.column = 0;
    }

    const fn has_own_marks(&self) -> bool {
        !self.is_imported && self.loaded.is_none()
    }

    /// Steps past the columns that row spans from above take.
    fn cover(&mut self) {
        let column = self.taken.free(self.column);
        self.add_marks(Mark::Rowspan, self.column..column);
        self.column = column;
    }

    fn add_marks(&mut self, mark: Mark, columns: std::ops::Range<u64>) {
        if self.has_own_marks() && !self.is_counts_only {
            self.cells.extend(columns.map(|_| mark.cell()));
        }
    }

    /// Adds `cell`, saved from `pm_cell`, with its counts and marks. Returns whether it spans both ways in the tree.
    pub(super) fn push(&mut self, mut cell: Node, pm_cell: &Node) -> bool {
        self.cover();
        let given = Size::of(pm_cell);
        let mut size = self.written(given, self.index, self.saved);
        // A `^` below a cell of more than one column joins nothing (C2-B-172).
        size.rows = if size.columns > 1 && self.has_own_marks() {
            1
        } else {
            let left = self.group_end.saturating_sub(self.index);
            size.rows.min(u64::try_from(left).unwrap_or(u64::MAX))
        };
        if given.columns > 1 {
            cell.insert("colspan".into(), given.columns.into());
        }
        if size.rows > 1 {
            cell.insert("rowspan".into(), size.rows.into());
        }
        self.cells.push(cell);
        self.saved += 1;
        self.add_marks(Mark::Colspan, 1..size.columns);
        self.taken.take(self.column, size);
        self.column += size.columns;
        size.columns > 1 && size.rows > 1
    }

    /// The cells of the row.
    pub(super) fn end_row(&mut self) -> Vec<Node> {
        self.cover();
        self.width = self.width.max(self.column);
        self.taken.next_row();
        let cells = std::mem::take(&mut self.cells);
        let loaded = self.loaded.as_ref().and_then(|rows| rows.get(self.index));
        match loaded.and_then(|row| row.pattern.as_ref()) {
            Some(pattern) => with_loaded_marks(cells, pattern),
            None => cells,
        }
    }

    /// The `columns` of the table, filled up to the written width. A count above the limit keeps the `listed` ones, and
    /// the writer reports them.
    pub(super) fn columns(&self, mut listed: Vec<Value>) -> Vec<Value> {
        let width = usize::try_from(self.width).unwrap_or(usize::MAX);
        if !self.has_limited {
            listed.truncate(width);
        }
        if listed.len() < width {
            listed.resize(width, typed("table_column").into());
        }
        listed
    }
}

/// The records of the rows where `rows` are the rows of the loaded table, in their order and sections.
fn loaded_rows(rows: &[Row], table: &Node) -> Option<Vec<LoadedRow>> {
    let table = LoadedTable::deserialize(table).ok()?;
    if table.count != rows.len() || table.sections.len() != rows.len() {
        return None;
    }
    let places = rows.iter().zip(table.sections).enumerate();
    let records = places.map(|(at, (row, section))| {
        let is_in_place = row.carve.get("$section") == Some(&section.into());
        let record = LoadedRow::deserialize(&row.carve).ok()?;
        (is_in_place && record.index == at).then_some(record)
    });
    records.collect()
}

/// Whether the row has its loaded cells with their loaded counts.
fn has_loaded_sizes(row: &Row, loaded: &LoadedRow) -> bool {
    let mut cells = row.cells.iter().zip(&loaded.sizes).enumerate();
    loaded.sizes.len() == row.cells.len()
        && cells.all(|(at, (cell, size))| {
            Size::of(cell) == *size && carve_value(cell, "$cellIndex") == Some(&at.into())
        })
}

/// Whether the row has its loaded cells with their loaded counts and cell types.
fn has_loaded_cells(row: &Row, loaded: &LoadedRow) -> bool {
    has_loaded_sizes(row, loaded)
        && row
            .cells
            .iter()
            .map(is_header)
            .eq(loaded.headers.iter().copied())
}

/// `cells` with the marks of the loaded row between them, or as they are where the pattern does not fit.
fn with_loaded_marks(cells: Vec<Node>, pattern: &[Option<Mark>]) -> Vec<Node> {
    if pattern.iter().filter(|mark| mark.is_none()).count() != cells.len() {
        return cells;
    }
    let mut cells = cells.into_iter();
    let slots = pattern
        .iter()
        .filter_map(|mark| mark.map_or_else(|| cells.next(), |mark| Some(mark.cell())));
    slots.collect()
}
