//! The rows of the pipe tables of a source by their lines.

use super::Rows;
use super::form_tables::FormTable;
use crate::write::node::span;

/// The lines of a row by index: the first, the one behind the last, and the byte column of its pipe.
struct Place {
    from: usize,
    end: usize,
    column: usize,
}

pub(super) struct RowLines<'s> {
    lines: Vec<&'s str>,
    starts: Vec<usize>,
}

impl<'s> RowLines<'s> {
    pub(super) fn of(source: &'s str) -> Self {
        let lines: Vec<_> = source.split('\n').collect();
        let mut next = 0;
        let starts = lines.iter().map(|line| {
            let start = next;
            next += line.len() + 1;
            start
        });
        let starts = starts.collect();
        Self { lines, starts }
    }

    /// The line that holds the byte `offset`.
    fn line_at(&self, offset: usize) -> usize {
        self.starts
            .partition_point(|start| *start <= offset)
            .saturating_sub(1)
    }

    fn starts_with(&self, line: usize, column: usize, mark: char) -> bool {
        let rest = self.lines.get(line).and_then(|line| line.get(column..));
        rest.is_some_and(|rest| rest.starts_with(mark))
    }

    /// The width of the quote marks and blanks in front of a line.
    fn indent(&self, line: usize) -> usize {
        let line = self.lines.get(line).copied().unwrap_or("");
        line.len() - line.trim_start_matches([' ', '>']).len()
    }

    /// The place of each row of `table`, which is read from the source; empty for a delimited table.
    fn places(&self, table: &FormTable<'_>) -> Vec<Place> {
        let Some((start, _)) = table.table.lookup("/children/0").and_then(span) else {
            return Vec::new();
        };
        let mut next = self.line_at(start);
        let mut places = Vec::with_capacity(table.rows.len());
        for row in &table.rows {
            // The first row of a note stands behind its label. A row over more than one line has no place of its own.
            let own = span(row.row).map(|(start, _)| start);
            let own = own
                .or_else(|| places.is_empty().then_some(start))
                .map(|start| {
                    let line = self.line_at(start);
                    (
                        line,
                        start - self.starts.get(line).copied().unwrap_or(start),
                    )
                });
            let mut from = own.map_or(next, |(line, _)| line);
            let column_at = |line| own.map_or_else(|| self.indent(line), |(_, column)| column);
            while from < self.lines.len() && !self.starts_with(from, column_at(from), '|') {
                from += 1;
            }
            if from == self.lines.len() {
                break;
            }
            let column = column_at(from);
            next = from + 1;
            while self.starts_with(next, column, '+') {
                next += 1;
            }
            places.push(Place {
                from,
                end: next,
                column,
            });
        }
        places
    }

    /// The lines of each row of `table` without what stands in front of them.
    pub(super) fn rows(&self, table: &FormTable<'_>) -> Vec<Vec<String>> {
        let row = |place: Place| {
            let lines = self.lines.get(place.from..place.end).unwrap_or_default();
            let lines = lines
                .iter()
                .map(|line| line.get(place.column..).unwrap_or(""));
            lines.map(str::to_string).collect()
        };
        self.places(table).into_iter().map(row).collect()
    }

    /// The number of rows of `table` that have a place.
    pub(super) fn count(&self, table: &FormTable<'_>) -> usize {
        self.places(table).len()
    }

    fn copied(&self, from: usize, to: usize) -> impl Iterator<Item = String> {
        let kept = self.lines.get(from..to).unwrap_or_default();
        kept.iter().map(ToString::to_string)
    }

    /// The source with the lines `rows` in the place of those of the `tables` it reads as.
    pub(super) fn with(&self, tables: &[FormTable<'_>], rows: &Rows<&[String]>) -> String {
        let mut changes = Vec::with_capacity(rows.len());
        let mut placed: Option<(usize, Vec<Place>)> = None;
        for (&(at, index), lines) in rows {
            if placed.as_ref().is_none_or(|(table, _)| *table != at) {
                placed = tables.get(at).map(|table| (at, self.places(table)));
            }
            if let Some(place) = placed.as_ref().and_then(|(_, places)| places.get(index)) {
                changes.push((place.from, place.end, place.column, *lines));
            }
        }
        changes.sort_by_key(|(from, ..)| *from);
        let mut out: Vec<String> = Vec::with_capacity(self.lines.len());
        let mut next = 0;
        for (from, end, column, lines) in changes {
            out.extend(self.copied(next, from));
            let line = self.lines.get(from).copied().unwrap_or("");
            let prefix = line.get(..column).unwrap_or("");
            let inner = inner_prefix(prefix);
            for (at, written) in lines.iter().enumerate() {
                let prefix = if at == 0 { prefix } else { &inner };
                out.push(format!("{prefix}{written}"));
            }
            next = end;
        }
        out.extend(self.copied(next, self.lines.len()));
        out.join("\n")
    }
}

/// What stands in front of a further line of a row: the quote marks, and blanks for all else.
fn inner_prefix(prefix: &str) -> String {
    let before = std::iter::once(' ').chain(prefix.chars());
    let behind = prefix.chars().skip(1).chain(['\0']);
    let is_quote = |((before, mark), behind): ((char, char), char)| {
        if mark == '>' && before == ' ' && behind == ' ' {
            '>'
        } else {
            ' '
        }
    };
    before
        .zip(prefix.chars())
        .zip(behind)
        .map(is_quote)
        .collect()
}
