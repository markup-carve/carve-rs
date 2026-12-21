//! Map retained table cells back to file bytes for payload lint (C2-N-045 to C2-N-047).
use super::lines::{bounds, file_lines, is_marker_line};
use crate::ast::NodeKind;
use crate::view::V;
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

fn kind(node: V<'_>) -> NodeKind {
    NodeKind::from_name(node.ty().as_str().unwrap_or_default())
}

impl Projection {
    pub(crate) fn of(node: V<'_>) -> Option<Self> {
        let table = node.at("children").item(0);
        if kind(table) != NodeKind::Table {
            return None;
        }
        let options = node.at("options");
        let cols = options.at("cols");
        let columns = if let Some((first, last)) = cols.as_str().and_then(bounds) {
            Columns::Numbers(first, last)
        } else if let Some(names) = cols.as_array() {
            Columns::Names(
                names
                    .iter()
                    .filter_map(|n| n.as_str().map(str::to_owned))
                    .collect(),
            )
        } else {
            Columns::All
        };
        let groups = table.at("children").as_array()?;
        let count = |which| {
            groups
                .iter()
                .find(|g| kind(*g) == which)
                .and_then(|g| g.at("children").as_array())
                .map_or(0, crate::view::Arr::len)
        };
        Some(Self {
            sep: if options.at("code").as_str() == Some("tsv") {
                '\t'
            } else {
                ','
            },
            head: count(NodeKind::TableHead),
            foot: count(NodeKind::TableFoot),
            rows: options.at("rows").as_str().and_then(bounds),
            columns,
        })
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
        let wanted: HashSet<_> = names.iter().map(String::as_str).collect();
        header
            .iter()
            .enumerate()
            .filter_map(|(index, range)| {
                let raw = text.get(range.clone())?;
                let name = raw
                    .strip_prefix('"')
                    .and_then(|v| v.strip_suffix('"'))
                    .map_or_else(
                        || raw.to_owned(),
                        |v| v.replace("\"\"", "\"").replace("\r\n", "\n"),
                    );
                wanted.contains(name.as_str()).then_some(index)
            })
            .collect()
    }
}
