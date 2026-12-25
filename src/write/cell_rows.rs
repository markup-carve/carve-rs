//! C2-L-035, C2-W-117: the rows of a pipe table that the content of one cell takes. A hard break ends a row with its
//! backslash, and any other line end of the content is a space.

use super::Writer;
use super::flatten::is_mark;
use super::grammar::LINE_COMMENT;
use super::inline::{is_line_comment, written_breaks};
use super::node::{N, children, for_each_slot, id, kind, list, s, text};
use super::state::{lose, lose_at};
use crate::ast::NodeKind;
use crate::view::{Arr, V};

/// How the writer laid out a cell whose content is more than one line.
#[derive(Clone, Copy, Default)]
pub struct CellRows {
    /// The rows are those of the sidecar.
    pub recorded: bool,
    /// Two lines of the content stand in one row, where the break between them is a space.
    pub joined: bool,
}

/// C2-W-067: notes the hard breaks of `cell` that stand inside a form that no row crosses. The marks around any other
/// one are split before the write.
pub(super) fn note_held_breaks(w: &mut Writer<'_>, cell: N<'_>) {
    let Some(block) = children(cell).first() else {
        return;
    };
    let mut held = Vec::new();
    collect_held(children(block), false, &mut held);
    if !held.is_empty() {
        w.sources.held_breaks.extend(held);
    }
}

fn collect_held(nodes: Arr<'_>, inside: bool, held: &mut Vec<usize>) {
    for node in nodes {
        match kind(node) {
            NodeKind::Text | NodeKind::Code => {}
            NodeKind::HardBreak if inside => held.push(id(node)),
            NodeKind::Ruby => {
                for pair in list(node, "pairs").unwrap_or_else(Arr::empty) {
                    for (slot, inside) in [("base", inside), ("annotation", true)] {
                        collect_held(list(pair, slot).unwrap_or_else(Arr::empty), inside, held);
                    }
                }
            }
            // C2-A-175: small caps are written as their content.
            k if is_mark(k) => {
                collect_held(children(node), inside || k != NodeKind::SmallCaps, held);
            }
            _ => {
                let inside = inside || !is_unmarked(node);
                for_each_slot(node, false, &mut |nodes, _, _| {
                    collect_held(nodes, inside, held);
                });
            }
        }
    }
}

/// C2-X-023: whether `node` is an extension whose content is written with no mark around it.
fn is_unmarked(node: V<'_>) -> bool {
    kind(node) == NodeKind::InlineExtension
        && s(node, "name").is_some_and(|name| name.contains('.'))
}

/// Reports each soft break of `cell`, which was written as `content`, and whether there is one.
pub(super) fn lose_soft_breaks(w: &mut Writer<'_>, cell: N<'_>, content: &str) -> bool {
    // The single character rules a comment out faster than its opener.
    let commented = content.contains('%') && content.contains(LINE_COMMENT);
    if !commented && !content.contains('\n') {
        return false;
    }
    let mut lost = false;
    for node in written_breaks(w, children(cell)) {
        if kind(node) == NodeKind::SoftBreak {
            lose(w, node, None);
            lost = true;
        }
    }
    lost
}

/// C2-W-117: reports each text of `cell` whose leading spaces end up as the padding of a continuation row.
pub(super) fn lose_leading_blanks(w: &mut Writer<'_>, cell: N<'_>) {
    let nodes = children(cell).first().map_or_else(Arr::empty, children);
    let mut before = None;
    let mut ends_row = false;
    for node in nodes {
        if ends_row
            && let Some(first) = first_leaf(node)
            && text(first).starts_with([' ', '\t'])
        {
            lose_at(w, first, Some("value"), Some(0));
        }
        ends_row = kind(node) == NodeKind::HardBreak && !before.is_some_and(ends_in_backslash);
        before = Some(node);
    }
}

/// The first text written for `node`, also through small caps, which are written as their content (C2-A-175).
fn first_leaf(mut node: V<'_>) -> Option<V<'_>> {
    while kind(node) == NodeKind::SmallCaps {
        node = children(node).first()?;
    }
    (kind(node) == NodeKind::Text).then_some(node)
}

/// Whether `node` is a line comment whose last backslash pairs with the one of a hard break behind it.
pub(super) fn ends_in_backslash(node: V<'_>) -> bool {
    is_line_comment(node)
        && s(node, "value").is_some_and(|value| crate::pair_marks::escaped(value, value.len()))
}

/// C2-I-102: a hard break that ends the cell is its backslash before the closing pad. A cell holding only a hard break
/// has no first line to break from, so it stands in the first row, whatever row the record names.
pub(super) fn terminal_break(cell: N<'_>, mut content: String) -> String {
    let nodes = children(cell).first().map_or_else(Arr::empty, children);
    if nodes.last().map(kind) != Some(NodeKind::HardBreak) || !content.ends_with("\\\n") {
        return content;
    }
    if nodes.len() == 1 {
        return "\\ ".into();
    }
    content.pop();
    content.push(' ');
    content
}

/// C2-L-035, C2-I-102: the fragments of the rows that `parts`, the lines of a cell, take: a space joins two lines, but
/// behind a line that ends in a hard break the next row starts.
pub(super) fn broken_rows(parts: &[String]) -> Vec<String> {
    let mut rows: Vec<String> = Vec::new();
    let mut row = String::new();
    for (at, part) in parts.iter().enumerate() {
        row.push_str(part);
        if at + 1 == parts.len() {
            break;
        }
        if ends_in_break(part) {
            let next = std::mem::take(&mut row);
            rows.push(fragment(next, rows.is_empty()));
        } else {
            row.push(' ');
        }
    }
    let last = fragment(row, rows.is_empty());
    match rows.last_mut() {
        // Without content behind it the break ends the cell.
        Some(end) if last.is_empty() => end.push(' '),
        _ => rows.push(last),
    }
    rows
}

/// The spaces that start a fragment behind the first are padding of the cell, and the text that holds them is reported.
fn fragment(row: String, first: bool) -> String {
    if first {
        return row;
    }
    row.trim_start_matches([' ', '\t']).to_string()
}

fn ends_in_break(part: &str) -> bool {
    part.ends_with('\\') && crate::pair_marks::escaped(part, part.len())
}
