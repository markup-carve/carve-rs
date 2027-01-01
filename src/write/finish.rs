//! The last steps of a write with a loss: the rows of the tables, live texts and stray code spans.

use super::live_text::{without_live_text, without_live_text_in};
use super::node::{kind, pointer};
use super::stray_code::{
    EscapedCode, Hints, Written, lost_texts, other_loss_paths, without_hinted_strays,
    without_stray_code,
};
use super::table_repair::{needs_repair, repair_tables, with_column_spans, with_losses};
use super::{Entry, ReadBack, Settings, has_loss};
use crate::api::WriterMark;
use crate::ast::NodeKind;
use crate::view::V;
use std::collections::HashSet;

/// `first`, a write of `doc`, with what a loss kept from reading back: the rows of its tables, and its texts. `again` is
/// that of [`without_stray_code`]. `read_back` keeps the parse of the source for the steps that follow.
pub(crate) fn finish_losses(
    doc: V<'_>,
    settings: &Settings,
    first: Written,
    read_back: &ReadBack<'_>,
    again: impl Fn(&EscapedCode) -> Option<Written>,
) -> Written {
    if loses_only_cell_blocks(&first.1) {
        return first;
    }
    #[cfg(test)]
    super::LOSS_SEARCHES.with(|count| count.set(count.get() + 1));
    if !needs_repair(doc, settings, &first.1) {
        let source = without_live_text_in(doc, first.0, &first.1, read_back);
        return without_stray_code(doc, (source, first.1), again);
    }
    let ((source, mut entries), fields) = repaired(doc, settings, first, again);
    if !fields.is_empty() {
        entries = with_losses(doc, entries, fields);
    }
    with_column_spans(doc, settings, (source, entries))
}

/// Whether the write with the reports `entries` lost nothing but blocks of table cells. Their text stands in the source, which
/// reads back as the tree with that text, so it holds no live text, no stray code and no row that a second write changes.
pub(crate) fn loses_only_cell_blocks(entries: &[Entry]) -> bool {
    let is_kept = |entry: &Entry| {
        entry.mark == WriterMark::Flattened || !has_loss(std::slice::from_ref(entry))
    };
    has_loss(entries) && entries.iter().all(is_kept)
}

/// `first` with its tables repaired, and with the escapes that lose the fewest texts. The lost fields of the cells whose
/// content reads back come on their own.
fn repaired(
    doc: V<'_>,
    settings: &Settings,
    first: Written,
    again: impl Fn(&EscapedCode) -> Option<Written>,
) -> (Written, Vec<Entry>) {
    let (repaired, fields) = repair_tables(doc, settings, first.clone());
    let lost = lost_texts(doc, &repaired);
    if lost == 0 {
        return (repaired, fields);
    }
    let source = without_live_text(doc, first.0, &first.1);
    let first = (source, first.1);
    // The stand-ins of an escaped write hide a loss, so its tables are read once more.
    let escaped = |hints: &Hints<'_>| {
        let escaped = without_hinted_strays(doc, first.clone(), hints, &again);
        (escaped.0 != first.0).then(|| repair_tables(doc, settings, escaped))
    };
    let mut best = Best {
        doc,
        nodes: lost_nodes(doc, &repaired),
        written: repaired.clone(),
        fields,
        lost,
    };
    // A span can join two cells, and only the reports of the repair name those. Of two equal writes the one stands that
    // escapes all of them.
    for found in [&repaired.1, &[][..]] {
        let mut hints = Hints {
            found,
            held: Vec::new(),
        };
        if let Some(rejected) = escaped(&hints).and_then(|second| best.take(second)) {
            hints.held = worse_tables(doc, &repaired, &rejected);
            if !hints.held.is_empty() {
                escaped(&hints).and_then(|third| best.take(third));
            }
        }
        if best.lost == 0 {
            break;
        }
    }
    (best.written, best.fields)
}

/// The number of nodes and of fields other than a value that `written` reports. A cell that takes in others is reported
/// with its paragraph, which adds nothing to the reports of those.
fn lost_nodes(doc: V<'_>, written: &Written) -> usize {
    let is_counted = |path: &&str| {
        let node = pointer(doc, path);
        node.is_none_or(|node| kind(node) != NodeKind::CellParagraph)
    };
    other_loss_paths(&written.1).filter(is_counted).count()
}

/// The write that loses the fewest texts, and then the fewest nodes, of those that lose no more nodes than the one before.
struct Best<'t> {
    doc: V<'t>,
    /// How many reports of nodes a write may have.
    nodes: usize,
    written: Written,
    /// The lost fields of the cells whose content reads back.
    fields: Vec<Entry>,
    lost: usize,
}

impl Best<'_> {
    /// Takes `next` if it loses less, or gives it back if it loses more nodes.
    fn take(&mut self, (next, fields): (Written, Vec<Entry>)) -> Option<Written> {
        let nodes = lost_nodes(self.doc, &next);
        if nodes > self.nodes {
            return Some(next);
        }
        let lost = lost_texts(self.doc, &next);
        if (lost, nodes) < (self.lost, self.nodes) {
            self.lost = lost;
            self.nodes = nodes;
            self.written = next;
            self.fields = fields;
        }
        None
    }
}

/// The paths of the tables where `second` reports a node that `first` does not.
fn worse_tables(doc: V<'_>, first: &Written, second: &Written) -> Vec<String> {
    let known: HashSet<_> = other_loss_paths(&first.1).collect();
    let added = other_loss_paths(&second.1).filter(|path| !known.contains(path));
    let table_of = |path: &str| {
        let mut above = path.match_indices('/').map(|(end, _)| end);
        above.find_map(|end| {
            let path = path.get(..end)?;
            let node = pointer(doc, path)?;
            (kind(node) == NodeKind::Table).then(|| path.to_string())
        })
    };
    let tables: HashSet<_> = added.filter_map(table_of).collect();
    tables.into_iter().collect()
}
