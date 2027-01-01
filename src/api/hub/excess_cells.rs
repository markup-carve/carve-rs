//! C2-T-085: GFM drops the cells of a body row beyond the columns of its header, so each such row is reported.

use super::super::Entry;
use super::super::record::{Assessment, ByteRange};
use super::fence_meta::line_starts;
use comrak::nodes::{Node, NodeValue};

const CODE: &str = "import-structure-repaired";
const FOREIGN_TYPE: &str = "tableRow";
const BLANK: [char; 2] = [' ', '\t'];

/// Which pipes end a cell.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PipeSplit {
    /// Those without a backslash in front, as in cmark-gfm.
    Bare,
    /// Those behind an even run of backslashes, none included, as in comrak.
    EvenRun,
}

impl PipeSplit {
    /// The split of `input`, whose pipes behind an even run took keys where `keyed`.
    pub(super) fn of(input: &str, keyed: bool) -> Self {
        if !keyed && super::reread::pipes::may_hold_even_run(input) {
            Self::EvenRun
        } else {
            Self::Bare
        }
    }

    fn ends_cell(self, before: &str) -> bool {
        let run = before.len() - before.trim_end_matches('\\').len();
        run == 0 || (self == Self::EvenRun && run.is_multiple_of(2))
    }
}

/// A body row of a GFM table with more cells than its header.
pub(crate) struct Row {
    /// The 1-based input line.
    pub(super) line: usize,
    /// The bytes of the container prefixes and the indent before the row.
    prefix: usize,
    /// The position in the table, whose header is row 1.
    number: usize,
    /// The columns of the header.
    columns: usize,
    /// The cells comrak read.
    cells: usize,
    /// The dropped ones of them.
    dropped: String,
    split: PipeSplit,
}

impl Row {
    /// Gives the dropped text its authored spelling.
    pub(super) fn read_back(&mut self, back: impl Fn(&str) -> Option<String>) {
        if let Some(text) = back(&self.dropped) {
            self.dropped = text;
        }
    }
}

/// Such rows of the tables in `trees` in source order, with the lines of `read`, the text comrak read: a pipe that a
/// placeholder hid from it ends no cell. comrak moves the notes to the end.
pub(super) fn rows(trees: &[Node<'_>], read: &str, split: PipeSplit) -> Vec<Row> {
    let starts = std::cell::LazyCell::new(|| line_starts(read));
    let mut rows = Vec::new();
    for node in trees.iter().flat_map(|root| root.descendants()) {
        let NodeValue::Table(table) = &node.data.borrow().value else {
            continue;
        };
        rows.extend(
            node.children()
                .enumerate()
                .skip(1)
                .filter_map(|(index, row)| {
                    let start = row.data.borrow().sourcepos.start;
                    let prefix = start.column.saturating_sub(1);
                    let (_, source) = row_source(read, &starts, start.line, prefix)?;
                    let cells: Vec<_> = Cells::new(source, PipeSplit::EvenRun).collect();
                    let columns = table.alignments.len();
                    let dropped = cells.get(columns..).filter(|cells| !cells.is_empty())?;
                    Some(Row {
                        line: start.line,
                        prefix,
                        number: index + 1,
                        columns,
                        cells: cells.len(),
                        dropped: dropped.join(" | "),
                        split,
                    })
                }),
        );
    }
    rows.sort_by_key(|row| row.line);
    rows
}

/// The row behind `prefix` bytes of the 1-based `line` of `text` without its outer blanks, and its offset.
fn row_source<'s>(
    text: &'s str,
    starts: &[usize],
    line: usize,
    prefix: usize,
) -> Option<(usize, &'s str)> {
    let start = *starts.get(line.checked_sub(1)?)? + prefix;
    let end = starts.get(line).copied().unwrap_or(text.len());
    let line = text.get(start..end)?.trim_end_matches(['\n', '\r']);
    let source = line.trim_start_matches(BLANK);
    let start = start + line.len() - source.len();
    Some((start, source.trim_end_matches(BLANK)))
}

/// One loss for each of `rows`.
pub(crate) fn losses(input: &str, rows: &[Row]) -> Vec<Entry> {
    let starts = line_starts(input);
    rows.iter()
        .filter_map(|row| {
            let (start, source) = row_source(input, &starts, row.line, row.prefix)?;
            let cells: Vec<_> = Cells::new(source, row.split).collect();
            // Another count means that a pipe was hidden, so the cells do not line up.
            let dropped = match cells.get(row.columns..) {
                Some(dropped) if cells.len() == row.cells => &dropped.join(" | "),
                _ => &row.dropped,
            };
            Some(entry(row, dropped, start, start + source.len()))
        })
        .collect()
}

/// Whether `entry` is a loss of this module, the only one of the GFM importer that `strict_losses` refuses.
pub(crate) fn is_loss(entry: &Entry) -> bool {
    entry.code == CODE && entry.foreign_type.as_deref() == Some(FOREIGN_TYPE)
}

fn entry(row: &Row, dropped: &str, start_offset: usize, end_offset: usize) -> Entry {
    let message = format!(
        "Table row {} has more cells than its header; dropped: {dropped}",
        row.number
    );
    let mut entry = Entry::new(CODE, "warning", "render-loss", message);
    entry.range = Some(ByteRange {
        start_offset,
        end_offset,
    });
    entry.foreign_type = Some(FOREIGN_TYPE.into());
    entry.assessment = Some(Assessment::new(row.line, "degraded", "exact"));
    entry
}

/// The cells of a row without its leading pipe.
struct Cells<'s> {
    rest: &'s str,
    split: PipeSplit,
}

impl<'s> Cells<'s> {
    fn new(row: &'s str, split: PipeSplit) -> Self {
        let rest = row.strip_prefix('|').unwrap_or(row);
        Self { rest, split }
    }
}

impl<'s> Iterator for Cells<'s> {
    type Item = &'s str;

    fn next(&mut self) -> Option<&'s str> {
        let rest = self.rest.trim_start_matches(BLANK);
        if rest.is_empty() {
            return None;
        }
        let end = rest
            .match_indices('|')
            .map(|(at, _)| at)
            .find(|&at| self.split.ends_cell(&rest[..at]));
        let (cell, after) = end.map_or((rest, ""), |at| (&rest[..at], &rest[at + 1..]));
        self.rest = after;
        Some(cell.trim_end_matches(BLANK))
    }
}
