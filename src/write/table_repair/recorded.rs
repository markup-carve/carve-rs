//! C2-W-083: the tables with a recorded delimited form, and the recorded lines of the rows at the paths of the table that
//! a row is written in again.

use super::cell_forms::{Item, list_of, same_cell};
use super::form_tables::{FormRow, is_mark};
use super::reports::Trees;
use crate::hash::{AddrMap, AddrSet};
use crate::view::V;
use crate::write::facts::Entry;
use crate::write::node::{id, pointer, trees_equal};
use crate::write::trim::moved_layout;

#[derive(Default)]
pub(super) struct Recorded {
    delimited: AddrSet<usize>,
    /// The path of each row with the entries of the row and its cells.
    rows: AddrMap<usize, (String, Vec<Entry>)>,
}

impl Recorded {
    pub(super) fn of(trees: &Trees<'_>, layout: Option<&[Entry]>) -> Self {
        let mut recorded = Self::default();
        for entry in layout.unwrap_or_default() {
            if matches!(entry.facts.source_format.as_deref(), Some("csv" | "tsv"))
                && let Some(table) = pointer(trees.supplied, &entry.path)
            {
                recorded.delimited.extend(trees.written_as(table));
            }
            let is_row = entry.facts.continuation_lines.is_some();
            let row = if is_row {
                Some(entry.path.as_str())
            } else if entry
                .facts
                .wraps
                .as_ref()
                .is_some_and(|wraps| !wraps.is_empty())
            {
                entry
                    .path
                    .rfind("/children/")
                    .and_then(|end| entry.path.get(..end))
            } else {
                None
            };
            let Some((path, node)) = row.and_then(|row| Some((row, pointer(trees.supplied, row)?)))
            else {
                continue;
            };
            for node in trees.written_as(node) {
                let (_, entries) = recorded
                    .rows
                    .entry(node)
                    .or_insert_with(|| (path.to_string(), Vec::new()));
                entries.push(entry.clone());
            }
        }
        recorded
    }

    pub(super) fn is_delimited(&self, table: V<'_>) -> bool {
        self.delimited.contains(&id(table))
    }

    pub(super) fn holds(&self, row: V<'_>) -> bool {
        self.rows.contains_key(&id(row))
    }

    /// Leaves out the recorded lines of the cells of `row` that the first source, `read`, does not hold.
    pub(super) fn keep_read(&mut self, row: &FormRow<'_>, read: &FormRow<'_>) {
        let at = id(row.row);
        let Some((path, entries)) = self.rows.get_mut(&at) else {
            return;
        };
        let count = entries.len();
        entries.retain(|entry| {
            let below = entry.path.strip_prefix(path.as_str());
            let cell = below.and_then(|below| below.strip_prefix("/children/"));
            cell.is_none_or(|cell| {
                let index = cell
                    .parse()
                    .ok()
                    .and_then(|index| content_index(row.row, index));
                let pair = index.and_then(|at| row.cells.get(at).zip(read.cells.get(at)));
                pair.is_some_and(|(own, read)| same_cell(own, read))
            })
        });
        if entries.len() < count && entries.iter().all(|entry| entry.facts.wraps.is_none()) {
            self.rows.remove(&at);
        }
    }

    /// The entries of `row` at `place`, where it is written with the content `cells`. A cell with a wrap that its new
    /// content does not hold has none.
    pub(super) fn at(&self, row: V<'_>, cells: &[Vec<Item<'_>>], place: &str) -> Vec<Entry> {
        let Some((from, entries)) = self.rows.get(&id(row)) else {
            return Vec::new();
        };
        let forward = |path: &str| {
            let below = path.strip_prefix(from.as_str())?;
            moved_below(row, cells, below).map(|below| format!("{place}{below}"))
        };
        let wraps = |entry: &Entry| entry.facts.wraps.as_ref().map_or(0, Vec::len);
        let is_whole = |entry: &&Entry| {
            let moved = entry
                .facts
                .wraps
                .iter()
                .flatten()
                .all(|wrap| forward(&wrap.path).is_some());
            moved && forward(&entry.path).is_some()
        };
        let kept: Vec<_> = entries.iter().filter(is_whole).cloned().collect();
        if kept.iter().all(|entry| wraps(entry) == 0)
            && entries.iter().any(|entry| wraps(entry) > 0)
        {
            return Vec::new();
        }
        moved_layout(&kept, forward)
    }
}

/// The path `below` a row at the same node of its new content.
fn moved_below(row: V<'_>, cells: &[Vec<Item<'_>>], below: &str) -> Option<String> {
    let Some(rest) = below.strip_prefix("/children/") else {
        return below.is_empty().then(String::new);
    };
    let (cell, rest) = rest.split_once('/').unwrap_or((rest, ""));
    if rest.is_empty() {
        return Some(below.to_string());
    }
    let (at, tail) = rest
        .strip_prefix("children/0/children/")
        .map(|rest| rest.split_once('/').unwrap_or((rest, "")))?;
    let index = cell.parse::<usize>().ok()?;
    let old = list_of(row, "children").get(index)?;
    let node = list_of(old.lookup("/children/0")?, "children").get(at.parse::<usize>().ok()?)?;
    let items = cells.get(content_index(row, index)?)?;
    let to = items.iter().position(|item| {
        matches!(item.from.as_slice(), [from] if id(*from) == id(node))
            && trees_equal(item.node, node)
    })?;
    let tail = if tail.is_empty() {
        String::new()
    } else {
        format!("/{tail}")
    };
    Some(format!("/children/{cell}/children/0/children/{to}{tail}"))
}

/// The place of the cell `index` of `row` among those that are no mark of a span.
fn content_index(row: V<'_>, index: usize) -> Option<usize> {
    let before = list_of(row, "children").iter().take(index);
    index.checked_sub(before.filter(|cell| is_mark(*cell)).count())
}
