//! C2-L-035, C2-W-117: the rows of a pipe table that the content of one cell takes. A hard break ends a row with its
//! backslash, and any other line end of the content is a space.

use super::Writer;
use super::flatten::is_mark;
use super::grammar::{LINE_COMMENT, fragment_key};
use super::inline::{is_line_comment, written_breaks};
use super::node::{N, children, for_each_slot, id, int, kind, list, s, text};
use super::state::{Wrap, content_order, lose, lose_at};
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

/// For each fragment of `cell` behind the first, in content order, its continuation row and
/// covered column as the record gives them (C2-W-067). C2-L-006: a wrap past the continuation
/// rows of its row or the columns of its cell, or not behind the one before it in the order the
/// reader joins fragments (C2-B-184), contradicts the record.
fn fragment_places(
    w: &Writer<'_>,
    row: V<'_>,
    cell: V<'_>,
    count: usize,
) -> Option<Vec<(i64, i64)>> {
    let wraps = w.fact(cell)?.wraps.as_ref()?;
    if wraps.len() != count {
        return None;
    }
    wrap_places(w, row, cell, wraps)
}

fn wrap_places(w: &Writer<'_>, row: V<'_>, cell: V<'_>, wraps: &[Wrap]) -> Option<Vec<(i64, i64)>> {
    let below = w.fact(row).and_then(|f| f.continuation_lines).unwrap_or(0);
    let columns = int(cell, "colspan").unwrap_or(1);
    let mut places: Vec<(i64, i64)> = Vec::with_capacity(wraps.len());
    for wrap in content_order(wraps).iter() {
        let (line, col) = (wrap.line, wrap.col.unwrap_or(0));
        let (last_line, last_col) = places.last().copied().unwrap_or((0, 0));
        if wrap.row.unwrap_or(0) != 0
            || line < 1
            || line > below
            || col < 0
            || col >= columns
            || fragment_key(0, col, line) <= fragment_key(0, last_col, last_line)
        {
            return None;
        }
        places.push((line, col));
    }
    Some(places)
}

/// C2-W-059: the places of the `count` fragments behind the first where an edit added hard breaks to a cell whose
/// recorded rows end its line comments. Each fragment takes the next row, so a comment still ends at its record.
fn comment_places(
    w: &Writer<'_>,
    row: V<'_>,
    cell: V<'_>,
    count: usize,
) -> Option<Vec<(i64, i64)>> {
    let wraps = w.fact(cell)?.wraps.as_ref()?;
    let mut content = children(cell).iter().flat_map(children);
    if wraps.is_empty() || wraps.len() >= count || !content.any(is_line_comment) {
        return None;
    }
    let places = wrap_places(w, row, cell, wraps)?;
    let own = places.iter().all(|&(_, col)| col == 0);
    own.then(|| (1..).zip(std::iter::repeat_n(0, count)).collect())
}

/// The places of `parts`, the lines of `cell`, behind the first, or `None` where the record does not fit. With a `soft`
/// break only the record as it stands does, since the line behind that break starts no row.
pub(super) fn recorded_places(
    w: &Writer<'_>,
    (row, cell): (V<'_>, V<'_>),
    parts: &mut Vec<String>,
    soft: bool,
) -> Option<Vec<(i64, i64)>> {
    let below = parts.len().checked_sub(1).filter(|below| *below > 0)?;
    let recorded = fragment_places(w, row, cell, below);
    if recorded.is_some() || soft {
        return recorded;
    }
    let mut places = comment_places(w, row, cell, below)?;
    for part in parts.iter_mut().skip(1) {
        *part = part.trim_start_matches([' ', '\t']).to_owned();
    }
    // C2-I-102: without content behind it a break ends the cell.
    if parts.pop_if(|last| last.is_empty()).is_some() {
        places.pop();
        if let Some(end) = parts.last_mut() {
            end.push(' ');
        }
    }
    Some(places)
}

/// The line of each of the `count` fragments of `cell` in its row, or `None` where no record fits.
pub(super) fn fragment_lines(
    w: &Writer<'_>,
    row: V<'_>,
    cell: V<'_>,
    count: usize,
) -> Option<Vec<usize>> {
    let places = fragment_places(
        w,
        row,
        cell,
        count.checked_sub(1).filter(|below| *below > 0)?,
    )?;
    let below = places.into_iter().map(|(line, _)| usize::try_from(line));
    std::iter::once(Ok(0))
        .chain(below)
        .collect::<Result<_, _>>()
        .ok()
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
            w.sources.cell_blanks.insert(id(node), None);
            lost = true;
        }
    }
    lost
}

/// C2-W-117: `content` without the blanks at its start, which read as the padding of the cell. A cell of texts keeps them,
/// since a delimited table can hold them.
pub(super) fn without_padding(cell: N<'_>, content: String, w: &mut Writer<'_>) -> String {
    let content = terminal_break(cell, content);
    let kept = content.trim_start_matches([' ', '\t']);
    if kept.len() == content.len() || !holds_mark(w, cell) {
        return content;
    }
    lose_leading_blanks(w, cell);
    kept.to_string()
}

/// Whether `cell` holds more than texts, breaks, comments and nodes that are written as those.
fn holds_mark(w: &Writer<'_>, cell: N<'_>) -> bool {
    let mut nodes = Vec::new();
    let content = children(cell).first().map_or_else(Arr::empty, children);
    row_nodes(w, content, &mut nodes);
    nodes.iter().any(|node| {
        !matches!(
            kind(*node),
            NodeKind::Text | NodeKind::SoftBreak | NodeKind::HardBreak | NodeKind::Comment
        ) && !w.is_lost(*node)
    })
}

/// C2-W-117: reports each text of `cell` whose leading spaces end up as the padding of a row.
pub(super) fn lose_leading_blanks(w: &mut Writer<'_>, cell: N<'_>) {
    let mut nodes = Vec::new();
    row_nodes(
        w,
        children(cell).first().map_or_else(Arr::empty, children),
        &mut nodes,
    );
    let mut before = None;
    let mut starts_row = true;
    for node in nodes {
        let first = Some(node).filter(|node| starts_row && kind(*node) == NodeKind::Text);
        if let Some(first) = first.filter(|first| text(*first).starts_with([' ', '\t'])) {
            lose_at(w, first, Some("value"), Some(0));
            w.sources.cell_blanks.insert(id(first), Some(0));
        }
        let is_blank = first.is_some_and(|first| text(first).trim_matches([' ', '\t']).is_empty());
        starts_row = match kind(node) {
            NodeKind::HardBreak => !before.is_some_and(ends_in_backslash),
            NodeKind::SoftBreak => starts_row,
            _ => is_blank,
        };
        before = Some(node);
    }
}

/// The nodes of the row, with each ruby behind the nodes of its bases. C2-A-175: a base is written flat into the row, and
/// the annotation behind it ends no row. Small caps and a fallback are written as their content too.
fn row_nodes<'v>(w: &Writer<'_>, nodes: Arr<'v>, out: &mut Vec<V<'v>>) {
    for node in nodes {
        match kind(node) {
            NodeKind::Ruby => {
                for pair in list(node, "pairs").unwrap_or_else(Arr::empty) {
                    row_nodes(w, list(pair, "base").unwrap_or_else(Arr::empty), out);
                    out.push(pair);
                }
            }
            NodeKind::SmallCaps => row_nodes(w, children(node), out),
            NodeKind::InlineExtension if w.is_lost(node) => {
                let content = list(node, "fallback").unwrap_or_else(|| children(node));
                row_nodes(w, content, out);
            }
            _ => out.push(node),
        }
    }
}

/// Whether `node` is a line comment whose last backslash pairs with the one of a hard break behind it.
pub(super) fn ends_in_backslash(node: V<'_>) -> bool {
    is_line_comment(node)
        && s(node, "value").is_some_and(|value| crate::pair_marks::escaped(value, value.len()))
}

/// C2-I-102: a hard break that ends the cell is its backslash before the closing pad. A cell holding only a hard break
/// has no first line to break from, so it stands in the first row, whatever row the record names.
fn terminal_break(cell: N<'_>, mut content: String) -> String {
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
/// behind a line that ends in a hard break the next row starts. C2-W-067: a cell of soft breaks alone is an empty cell,
/// so its breaks leave no space.
pub(super) fn broken_rows(parts: &[String]) -> Vec<String> {
    if parts.iter().all(String::is_empty) {
        return vec![String::new()];
    }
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
