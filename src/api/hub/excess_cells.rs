//! C2-T-085: GFM drops the cells of a body row beyond the columns of its header, so each such row is reported.

use super::super::Entry;
use super::super::record::{Assessment, ByteRange};
use super::fence_meta::line_starts;
use comrak::nodes::{Node, NodeValue};

const CODE: &str = "import-structure-repaired";
const FOREIGN_TYPE: &str = "tableRow";
const BLANK: [char; 2] = [' ', '\t'];

/// A body row of a GFM table.
pub(crate) struct Row {
    /// The 1-based input line.
    pub(super) line: usize,
    /// The bytes of the container prefixes and the indent before the row.
    prefix: usize,
    /// The position in the table, whose header is row 1.
    number: usize,
    /// The columns of the header.
    columns: usize,
}

/// The body rows of the tables in `trees` in source order, with the lines comrak read. comrak moves the notes to the end.
pub(super) fn rows(trees: &[Node<'_>]) -> Vec<Row> {
    let mut rows = Vec::new();
    for node in trees.iter().flat_map(|root| root.descendants()) {
        let NodeValue::Table(table) = &node.data.borrow().value else {
            continue;
        };
        rows.extend(node.children().enumerate().skip(1).map(|(index, row)| {
            let start = row.data.borrow().sourcepos.start;
            Row {
                line: start.line,
                prefix: start.column.saturating_sub(1),
                number: index + 1,
                columns: table.alignments.len(),
            }
        }));
    }
    rows.sort_by_key(|row| row.line);
    rows
}

/// One loss for each of `rows` that has more cells than its header.
pub(crate) fn losses(input: &str, rows: &[Row]) -> Vec<Entry> {
    let starts = line_starts(input);
    rows.iter()
        .filter_map(|row| {
            let start = *starts.get(row.line.checked_sub(1)?)? + row.prefix;
            let end = starts.get(row.line).copied().unwrap_or(input.len());
            let line = input.get(start..end)?.trim_end_matches(['\n', '\r']);
            let source = line.trim_start_matches(BLANK);
            let start = start + line.len() - source.len();
            let source = source.trim_end_matches(BLANK);
            let dropped = dropped_cells(source, row.columns)?;
            Some(entry(row, &dropped, start, start + source.len()))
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
    entry.assessment = Some(Assessment::new(row.line, "dropped", "exact"));
    entry
}

/// The source of the cells past `columns`, or `None` where the row has none.
fn dropped_cells(row: &str, columns: usize) -> Option<String> {
    let mut cells = Cells(row.strip_prefix('|').unwrap_or(row)).skip(columns);
    let mut dropped = cells.next()?.to_string();
    for cell in cells {
        dropped.push_str(" | ");
        dropped.push_str(cell);
    }
    Some(dropped)
}

/// The cells of a row without its leading pipe. As in cmark-gfm, no pipe behind a backslash ends a cell.
struct Cells<'s>(&'s str);

impl<'s> Iterator for Cells<'s> {
    type Item = &'s str;

    fn next(&mut self) -> Option<&'s str> {
        let rest = self.0.trim_start_matches(BLANK);
        if rest.is_empty() {
            return None;
        }
        let end = rest
            .match_indices('|')
            .map(|(at, _)| at)
            .find(|&at| !rest[..at].ends_with('\\'));
        let (cell, after) = end.map_or((rest, ""), |at| (&rest[..at], &rest[at + 1..]));
        self.0 = after;
        Some(cell.trim_end_matches(BLANK))
    }
}
