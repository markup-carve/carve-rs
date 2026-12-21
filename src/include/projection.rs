//! Map retained table cells back to file bytes for payload lint (C2-N-045 to C2-N-047).
use super::lines::{bounds, file_lines, is_marker_line};
use crate::ast::Node;
use crate::ast::owned::{IncludeCode, IncludeColumns, IncludeOptions};
use std::collections::HashSet;
use std::ops::Range;

#[derive(Clone, Eq, PartialEq, Hash)]
enum Columns {
    All,
    Numbers(usize, usize),
    Names(Vec<String>),
}

#[derive(Clone, Eq, PartialEq, Hash)]
pub(crate) struct Projection {
    sep: char,
    head: usize,
    foot: usize,
    rows: Option<(usize, usize)>,
    columns: Columns,
}

impl Projection {
    pub(crate) fn of(table: &crate::ast::Table<'_>, options: IncludeOptions) -> Option<Self> {
        let sep = match options.code? {
            IncludeCode::Syntax(name) if name == "tsv" => '\t',
            IncludeCode::Syntax(name) if name == "csv" => ',',
            _ => return None,
        };
        let columns = match options.cols {
            Some(IncludeColumns::Range(range)) => {
                let (first, last) = bounds(&range)?;
                Columns::Numbers(first, last)
            }
            Some(IncludeColumns::Names(names)) => Columns::Names(names),
            None => Columns::All,
        };
        let mut projection = Self {
            sep,
            head: 0,
            foot: 0,
            rows: options.rows.as_deref().and_then(bounds),
            columns,
        };
        for group in table.children.iter() {
            match group {
                Node::TableHead(head) => projection.head += head.children.len(),
                Node::TableFoot(foot) => projection.foot += foot.children.len(),
                _ => {}
            }
        }
        Some(projection)
    }

    /// The ranges are in file order even when the projection reorders columns.
    pub(crate) fn fields(&self, text: &str, window: Range<usize>) -> Vec<Range<usize>> {
        let lines = file_lines(text);
        let mut records = Vec::new();
        let mut fields = Vec::new();
        let mut quoted = false;
        let mut start = 0;
        for (i, &offset) in lines.starts.iter().enumerate() {
            let line = lines.line(text, i);
            if !quoted {
                if is_marker_line(line) {
                    continue;
                }
                start = offset;
            }
            quoted = super::code::scan_quotes(line, self.sep, quoted, |end| {
                fields.push(start..offset + end);
                start = offset + end + self.sep.len_utf8();
            });
            if !quoted || i + 1 == lines.len() {
                fields.push(start..offset + line.len());
                records.push(std::mem::take(&mut fields));
            }
        }
        // The record reader drops one trailing empty line before assigning
        // footer rows. An empty quoted field still has source bytes.
        if records.len() > 1
            && records
                .last()
                .is_some_and(|row| matches!(row.as_slice(), [field] if field.is_empty()))
        {
            records.pop();
        }
        let names = self.named_columns(text, records.first().map(Vec::as_slice));
        let body_end = records.len().saturating_sub(self.foot);
        let mut retained = Vec::new();
        for (i, row) in records.into_iter().enumerate() {
            if i < self.head || i >= body_end || self.selected(i, &row, &window) {
                for (col, range) in row.into_iter().enumerate() {
                    if self.column(col, &names) {
                        retained.push(range);
                    }
                }
            }
        }
        retained
    }

    fn selected(&self, index: usize, row: &[Range<usize>], window: &Range<usize>) -> bool {
        match self.rows {
            Some((first, last)) => index + 1 >= first && index < last,
            None => row
                .first()
                .is_some_and(|field| window.contains(&field.start)),
        }
    }

    fn column(&self, index: usize, names: &HashSet<usize>) -> bool {
        match self.columns {
            Columns::All => true,
            Columns::Numbers(first, last) => index + 1 >= first && index < last,
            Columns::Names(_) => names.contains(&index),
        }
    }

    fn named_columns(&self, text: &str, header: Option<&[Range<usize>]>) -> HashSet<usize> {
        let (Columns::Names(names), Some(header)) = (&self.columns, header) else {
            return HashSet::new();
        };
        let Some((first, last)) = header.first().zip(header.last()) else {
            return HashSet::new();
        };
        let Some(raw) = text.get(first.start..last.end) else {
            return HashSet::new();
        };
        let wanted: HashSet<_> = names.iter().map(String::as_str).collect();
        crate::tree::delimited_records(&raw.replace("\r\n", "\n"), self.sep)
            .into_iter()
            .next()
            .unwrap_or_default()
            .into_iter()
            .enumerate()
            .filter_map(|(index, name)| wanted.contains(name.as_str()).then_some(index))
            .collect()
    }
}
