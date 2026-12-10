//! cmark-gfm drops one backslash before each pipe of a table cell before the
//! cell's inlines, so `[c\\|d]` in a cell is the label `c\|d`, which comrak
//! cannot hold in a cell (carve-rs#5346). The cell label, each definition of
//! the decoded label and each reference comrak resolved to such a definition
//! outside tables spell that pipe with one stand-in, [`Edit::Label`].

use super::super::enclosing::enclosing;
use super::{Edit, backslashes_before, span};
use crate::api::gfm::{authored_reference, closing_bracket, definition_labels, label_key};
use comrak::nodes::{AstNode, NodeValue};
use std::collections::HashSet;

/// Text that a label does not read as plain text (carve-js `VERBATIM`).
fn verbatim(label: &str) -> bool {
    label.contains(['`', '$', '<', '@']) || label.contains("://") || label.contains("www.")
}

/// The edits that give each label one spelling, where `pipe` is the key of
/// the `pipes` rewrite.
pub(super) fn edits<'a>(
    input: &str,
    starts: &[usize],
    root: &'a AstNode<'a>,
    pipe: char,
    edits: &mut Vec<(usize, usize, Edit)>,
) {
    let mut keys = HashSet::new();
    for (start, end) in cell_labels(input, starts, root, pipe) {
        let Some(label) = input.get(start..end) else {
            continue;
        };
        keys.insert(label_key(&cell_decoded(label, pipe)));
        for (at, _) in label.match_indices(pipe) {
            edits.push((start + at - 2, start + at + pipe.len_utf8(), Edit::Label));
        }
    }
    if keys.is_empty() {
        return;
    }
    let tables = spans_of(root, starts, input.len(), |v| {
        matches!(v, NodeValue::Table(_))
    });
    let mut moved = HashSet::new();
    for (start, end) in definition_labels(root, input) {
        let key = gfm_key(input.get(start..end).unwrap_or_default(), pipe);
        let in_table = tables.iter().any(|&(s, e)| start >= s && start < e);
        if !in_table && keys.contains(&key) && respelled(input, start, end, pipe, edits) {
            moved.insert(key);
        }
    }
    if !moved.is_empty() {
        outside_references(input, starts, root, pipe, &moved, edits);
    }
}

/// The label of a definition or reference as GFM reads it: `pipes` put its key
/// only for a pipe after an even backslash run.
fn gfm_key(raw: &str, pipe: char) -> String {
    label_key(&raw.replace(pipe, "|"))
}

/// `label` as the cell decodes it: one backslash fewer before each pipe.
fn cell_decoded(label: &str, pipe: char) -> String {
    let mut out = String::with_capacity(label.len());
    let mut run = 0usize;
    for c in label.chars() {
        if c == pipe || c == '|' && run > 0 {
            out.pop();
            out.push('|');
        } else {
            out.push(c);
        }
        run = if c == '\\' { run + 1 } else { 0 };
    }
    out
}

/// Spells the label `start..end` outside tables as the cell decodes it: the
/// last backslash and the pipe of each escaped pipe become the stand-in, and
/// the key of a bare pipe after an even run the pipe again.
fn respelled(
    input: &str,
    start: usize,
    end: usize,
    pipe: char,
    edits: &mut Vec<(usize, usize, Edit)>,
) -> bool {
    let bytes = input.as_bytes();
    let before = edits.len();
    for (at, found) in input
        .get(start..end)
        .unwrap_or_default()
        .match_indices(['|', pipe])
    {
        let at = start + at;
        if found != "|" {
            edits.push((at, at + pipe.len_utf8(), Edit::Insert("|")));
        } else if !backslashes_before(bytes, at).is_multiple_of(2) {
            edits.push((at - 1, at + 1, Edit::Label));
        }
    }
    edits.len() > before
}

/// The byte ranges of the nodes whose value `pick` accepts.
fn spans_of<'a>(
    root: &'a AstNode<'a>,
    starts: &[usize],
    len: usize,
    pick: impl Fn(&NodeValue) -> bool,
) -> Vec<(usize, usize)> {
    root.descendants()
        .filter(|n| pick(&n.data.borrow().value))
        .filter_map(|n| span(starts, n.data.borrow().sourcepos, len))
        .collect()
}

/// The byte ranges of the bracket labels of the table cells that hold a
/// pipe the cell decodes from an escape.
fn cell_labels<'a>(
    input: &str,
    starts: &[usize],
    root: &'a AstNode<'a>,
    pipe: char,
) -> Vec<(usize, usize)> {
    let len = input.len();
    let mut labels = Vec::new();
    for cell in root.descendants() {
        let data = cell.data.borrow();
        if !matches!(data.value, NodeValue::TableCell) {
            continue;
        }
        let Some((start, end)) = span(starts, data.sourcepos, len) else {
            continue;
        };
        let code = spans_of(cell, starts, len, |v| {
            matches!(
                v,
                NodeValue::Code(_) | NodeValue::HtmlInline(_) | NodeValue::Math(_)
            )
        });
        let text = input.get(start..end).unwrap_or_default();
        for (at, _) in text.match_indices('[') {
            let open = start + at;
            let in_code = code.iter().any(|&(s, e)| open >= s && open < e);
            if in_code || !backslashes_before(input.as_bytes(), open).is_multiple_of(2) {
                continue;
            }
            let Some(close) = text.get(at..).and_then(closing_bracket) else {
                continue;
            };
            let label = text.get(at + 1..at + close).unwrap_or_default();
            let escaped = label.contains(pipe)
                || label.match_indices('|').any(|(at, _)| {
                    !backslashes_before(input.as_bytes(), open + 1 + at).is_multiple_of(2)
                });
            if escaped && !label.starts_with('^') && !verbatim(label) {
                labels.push((open + 1, open + close));
            }
        }
    }
    labels
}

/// The labels of the references outside tables that comrak resolved to a
/// definition whose label is in `moved`.
fn outside_references<'a>(
    input: &str,
    starts: &[usize],
    root: &'a AstNode<'a>,
    pipe: char,
    moved: &HashSet<String>,
    edits: &mut Vec<(usize, usize, Edit)>,
) {
    let is_cell = |n: &'a AstNode<'a>| matches!(n.data.borrow().value, NodeValue::TableCell);
    for (node, cell) in enclosing(root, is_cell) {
        let data = node.data.borrow();
        if cell.is_some() || !matches!(data.value, NodeValue::Link(_) | NodeValue::Image(_)) {
            continue;
        }
        let Some((start, end)) = span(starts, data.sourcepos, input.len()) else {
            continue;
        };
        let raw = input.get(start..end).unwrap_or_default();
        let Some((key, _)) = authored_reference(raw) else {
            continue;
        };
        if moved.contains(&gfm_key(key, pipe)) {
            let from = start + (key.as_ptr() as usize - raw.as_ptr() as usize);
            respelled(input, from, from + key.len(), pipe, edits);
        }
    }
}
