//! C2-T-085: GFM drops the cells of a body row beyond the columns of its header, so each such row is reported.

use super::super::Entry;
use super::super::record::{Assessment, ByteRange};
use super::fence_meta::line_starts;
use super::node_id;
use comrak::nodes::{Node, NodeValue};

const CODE: &str = "import-structure-repaired";
const FOREIGN_TYPE: &str = "tableRow";
const BLANK: [char; 2] = [' ', '\t'];

/// A body row of a GFM table with more cells than its header.
pub(crate) struct Row {
    /// The 1-based input line.
    pub(super) line: usize,
    /// The node of its table.
    pub(super) table: usize,
    /// The bytes of the container prefixes and the indent before the row.
    prefix: usize,
    /// The position in the table, whose header is row 1.
    number: usize,
    /// How many pipes of the input row stand before the end of the last kept cell and of each dropped one.
    ends: Vec<usize>,
}

/// Such rows of the tables in `trees` in source order, with the lines of `read`, the text comrak read: a pipe that a
/// placeholder hid from it ends no cell, but `input_pipes` counts it. comrak moves the notes to the end.
pub(super) fn rows(
    trees: &[Node<'_>],
    read: &str,
    input_pipes: impl Fn(&str) -> usize,
) -> Vec<Row> {
    let starts = std::cell::LazyCell::new(|| line_starts(read));
    let mut rows = Vec::new();
    for node in trees.iter().flat_map(|root| root.descendants()) {
        let NodeValue::Table(table) = &node.data.borrow().value else {
            continue;
        };
        for (index, row) in node.children().enumerate().skip(1) {
            let start = row.data.borrow().sourcepos.start;
            let prefix = start.column.saturating_sub(1);
            let Some((_, source)) = row_source(read, &starts, start.line, prefix) else {
                continue;
            };
            let ends = cell_ends(source);
            if ends.len() <= table.alignments.len() {
                continue;
            }
            rows.push(Row {
                line: start.line,
                table: node_id(node),
                prefix,
                number: index + 1,
                ends: pipe_counts(source, &ends, &input_pipes)
                    .skip(table.alignments.len().saturating_sub(1))
                    .collect(),
            });
        }
    }
    rows.sort_by_key(|row| row.line);
    rows
}

/// The number of input pipes before each of `ends`.
fn pipe_counts(
    source: &str,
    ends: &[usize],
    input_pipes: impl Fn(&str) -> usize,
) -> impl Iterator<Item = usize> {
    let mut from = 0;
    let mut count = 0;
    ends.iter().map(move |&end| {
        count += input_pipes(source.get(from..end).unwrap_or_default());
        from = end;
        count
    })
}

/// Where comrak ends each cell of `row`: at a pipe behind an even run of backslashes, none included, or at the row's end.
fn cell_ends(row: &str) -> Vec<usize> {
    let mut ends = Vec::new();
    let mut from = usize::from(row.starts_with('|'));
    for (at, _) in row.match_indices('|').skip(from) {
        let before = row.get(from..at).unwrap_or_default();
        let run = before.len() - before.trim_end_matches('\\').len();
        if run.is_multiple_of(2) {
            ends.push(at);
            from = at + 1;
        }
    }
    if !row
        .get(from..)
        .unwrap_or_default()
        .trim_matches(BLANK)
        .is_empty()
    {
        ends.push(row.len());
    }
    ends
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
            Some(entry(
                row,
                &row.dropped(source),
                start,
                start + source.len(),
            ))
        })
        .collect()
}

impl Row {
    /// The dropped cells of the input row `source`.
    fn dropped(&self, source: &str) -> String {
        let pipes: Vec<usize> = source.match_indices('|').map(|(at, _)| at).collect();
        let at = |count: &usize| pipes.get(*count).copied().unwrap_or(source.len());
        let cells: Vec<&str> = self
            .ends
            .iter()
            .zip(self.ends.iter().skip(1))
            .map(|(before, end)| source.get(at(before) + 1..at(end)).unwrap_or_default())
            .map(|cell| cell.trim_matches(BLANK))
            .collect();
        cells.join(" | ")
    }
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
