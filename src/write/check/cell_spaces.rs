//! C2-L-035: a pipe table cell has no soft break, so the comparison reads a space in its place.

use super::super::inline::{IN_CELL, is_line_comment, without_breaks_around};
use super::super::node::{N, attrs, children, for_each_slot, id, is_break, text};
use super::super::state::Writer;
use super::match_chars::{drops_first_blanks, lose_line_start};
use super::{Check, Cursor};
use crate::ast::NodeKind;
use crate::view::Arr;
use crate::write::node::kind;
use std::borrow::Cow;

/// `es`, the content of `owner`, with the space that a cell writes in place of each soft break, and the no-break space
/// that a lost hard break reads as. The parse drops the spaces at the ends of a cell. Behind a line comment the row ends
/// instead (C2-L-021).
pub(super) fn with_cell_spaces<'e, 't>(
    w: &mut Writer<'t>,
    c: &Check<'t>,
    es: &'e [N<'t>],
    owner: N<'t>,
) -> Cow<'e, [N<'t>]> {
    if !(0..es.len()).any(|at| is_space(w, c, es, at)) {
        return Cow::Borrowed(es);
    }
    let es = if kind(owner) == NodeKind::CellParagraph {
        without_breaks_around(es)
    } else {
        es
    };
    let mut spaced = es.to_vec();
    for (at, node) in spaced.iter_mut().enumerate() {
        if is_space(w, c, es, at) {
            let replaced = kind(*node);
            *node = if replaced == NodeKind::HardBreak {
                w.no_break_space(*node)
            } else {
                w.stand_in(*node, "soft_break", " ")
            };
            w.lost_content.insert(id(*node), replaced);
        }
    }
    Cow::Owned(spaced)
}

fn is_space(w: &Writer<'_>, c: &Check<'_>, es: &[N<'_>], at: usize) -> bool {
    let Some(&node) = es.get(at) else {
        return false;
    };
    let in_cell = c.flags & IN_CELL != 0;
    let is_written_as_space = match kind(node) {
        NodeKind::SoftBreak => in_cell || c.places.is_some() && w.is_lost(node),
        NodeKind::HardBreak => in_cell && w.sp.lost.contains_place(id(node), None),
        _ => false,
    };
    let before = at.checked_sub(1).and_then(|before| es.get(before));
    is_written_as_space && !before.is_some_and(|before| is_line_comment(*before))
}

/// C2-W-088, C2-W-117: the blanks that start a line, or a row of a cell, count as absent, so the comparison goes on with
/// the first character that the parse holds. In a cell only those that
/// [`super::super::cell_rows::lose_leading_blanks`] reported are passed.
pub(super) fn skip_line_start<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    es: &[N<'t>],
    as_: Arr<'_>,
    (at, owner): (&mut Cursor, N<'t>),
) {
    let may_be_blank = |node: &N<'t>| {
        kind(*node) == NodeKind::Text
            && (text(*node).is_empty() || text(*node).starts_with([' ', '\t']))
    };
    if (at.vi, at.aj) != (0, 0) || !es.get(at.i).is_some_and(may_be_blank) {
        return;
    }
    let in_cell = c.flags & IN_CELL != 0;
    let before = at.i.checked_sub(1).and_then(|before| es.get(before));
    let starts_line = match before {
        None => in_cell || drops_first_blanks(owner),
        Some(node) if in_cell => kind(*node) == NodeKind::HardBreak,
        Some(node) => is_break(Some(*node)),
    };
    // A cell of a delimited table keeps its blanks, and so does a line of a line block.
    let first = as_.get(at.j).filter(|node| kind(*node) == NodeKind::Text);
    if !starts_line || first.is_some_and(|node| text(node).starts_with([' ', '\t'])) {
        return;
    }
    let Some((i, vi)) = behind_blanks(w, es, at.i, in_cell) else {
        return;
    };
    if in_cell {
        c.inline_context.lost_blanks = true;
    } else {
        // C2-A-040: an empty text beside another text is no node of its own.
        let skipped = es.get(at.i..i + usize::from(vi > 0)).unwrap_or_default();
        let is_empty = |node: &N<'t>| text(*node).is_empty();
        let next = es.get(i).map(|node| kind(*node));
        if skipped.iter().all(is_empty) && next == Some(NodeKind::Text) {
            return;
        }
        lose_skipped(c, skipped);
    }
    (at.i, at.vi) = (i, vi);
}

/// Reports the texts that start a line: those with blanks, or empty ones where they stand alone.
fn lose_skipped<'t>(c: &mut Check<'t>, skipped: &[N<'t>]) {
    let holds_blank = skipped.iter().any(|node| !text(*node).is_empty());
    for &node in skipped {
        if !holds_blank || !text(node).is_empty() {
            lose_line_start(c, node, 0);
        }
    }
}

/// The node of `es` and the offset in its value behind the blanks that start at `from`. None where they fill the line,
/// and where a blank of a cell has no report.
fn behind_blanks(
    w: &Writer<'_>,
    es: &[N<'_>],
    from: usize,
    in_cell: bool,
) -> Option<(usize, usize)> {
    let is_lost = |node: N<'_>| {
        w.lost_content.get(&id(node)) == Some(&NodeKind::SoftBreak)
            || w.sp.lost.contains_place(id(node), Some("value"))
    };
    for (i, node) in es.iter().enumerate().skip(from) {
        if kind(*node) != NodeKind::Text || attrs(*node).is_some() {
            let fills_line = !in_cell && is_break(Some(*node));
            return (!fills_line && i > from).then_some((i, 0));
        }
        let kept = text(*node).trim_start_matches([' ', '\t']);
        if in_cell && kept.len() < text(*node).len() && !is_lost(*node) {
            return (i > from).then_some((i, 0));
        }
        if !kept.is_empty() {
            return Some((i, text(*node).len() - kept.len())).filter(|place| *place != (from, 0));
        }
    }
    None
}

/// C2-W-059: a line comment of a cell takes the rest of its row, up to the backslash of the next hard break, and that
/// row joins with a space. What it takes has reports of its own.
pub(super) fn step_over_commented_break(
    c: &Check<'_>,
    es: &[N<'_>],
    as_: Arr<'_>,
    at: &mut Cursor,
) -> bool {
    let is_break = |node: &N<'_>| kind(*node) == NodeKind::HardBreak;
    let taken = at.j.checked_sub(1).and_then(|before| as_.get(before));
    let took_backslash =
        taken.is_some_and(|node| kind(node) == NodeKind::Comment && text(node).ends_with('\\'));
    if c.flags & IN_CELL == 0 || !took_backslash || at.aj != 0 {
        return false;
    }
    let Some(joined) = as_.get(at.j).filter(|node| kind(*node) == NodeKind::Text) else {
        return false;
    };
    let row = es.get(..at.i).unwrap_or_default().iter().rev();
    let commented = row
        .take_while(|node| !is_break(node))
        .any(|node| is_line_comment(*node));
    let behind = es.get(at.i..).unwrap_or_default();
    let (true, true, Some(ahead)) = (
        commented,
        text(joined).starts_with(' '),
        behind.iter().position(is_break),
    ) else {
        return false;
    };
    at.i += ahead + 1;
    at.vi = 0;
    if text(joined).len() == 1 {
        at.j += 1;
    } else {
        at.aj = 1;
    }
    true
}

/// Whether every write of `group` reports a loss, since a cell holds a soft break. False also where that is not certain:
/// a CR or a no-break space can end the line instead (C2-W-016, C2-W-022), an extension can read back as other nodes
/// (C2-X-023), and behind a line comment a row gives the break back (C2-L-021). The report of joined texts reads which
/// comments each spelling opens (carve-rs#6339).
pub(in crate::write) fn holds_unreadable_break(w: &Writer<'_>, group: Arr<'_>) -> bool {
    if w.sp.lost.is_empty() {
        return false;
    }
    let mut found = false;
    let mut pending: Vec<_> = group.iter().map(|node| (node, false)).collect();
    while let Some((node, in_row)) = pending.pop() {
        let in_row = match kind(node) {
            NodeKind::Text if may_end_line(w, text(node)) => return false,
            NodeKind::NonBreakingSpace
            | NodeKind::Comment
            | NodeKind::BlockExtension
            | NodeKind::InlineExtension
            | NodeKind::Include
            | NodeKind::Unknown => return false,
            NodeKind::CellParagraph if in_row => {
                found = found || holds_lost_break(w, node);
                in_row
            }
            NodeKind::Table => !w.sources.delimited_tables.contains(&id(node)),
            _ => in_row,
        };
        for_each_slot(node, false, &mut |slot, _, _| {
            pending.extend(slot.iter().map(|child| (child, in_row)));
        });
    }
    found
}

/// The breaks at the start of a row are lost with its blanks, which [`skip_line_start`] passes.
fn holds_lost_break(w: &Writer<'_>, cell: N<'_>) -> bool {
    let mut starts_row = true;
    children(cell).iter().any(|child| {
        let kind = kind(child);
        let is_lost = !starts_row && kind == NodeKind::SoftBreak && w.is_lost(child);
        starts_row = match kind {
            NodeKind::HardBreak => true,
            NodeKind::SoftBreak => starts_row,
            NodeKind::Text => starts_row && text(child).trim_start_matches([' ', '\t']).is_empty(),
            _ => false,
        };
        is_lost
    })
}

/// Whether a cell below `group` holds a hard break that is reported as lost.
pub(in crate::write) fn holds_lost_hard_break(w: &Writer<'_>, group: Arr<'_>) -> bool {
    let mut pending: Vec<_> = group.iter().map(|node| (node, false)).collect();
    while let Some((node, in_cell)) = pending.pop() {
        if in_cell && kind(node) == NodeKind::HardBreak && w.sp.lost.contains_place(id(node), None)
        {
            return true;
        }
        let in_cell = in_cell || kind(node) == NodeKind::CellParagraph;
        for_each_slot(node, false, &mut |slot, _, _| {
            pending.extend(slot.iter().map(|child| (child, in_cell)));
        });
    }
    false
}

/// Whether `value` holds a CR or, where the edges of the spelling are recorded, a percent sign that can open a comment.
fn may_end_line(w: &Writer<'_>, value: &str) -> bool {
    value.contains('\r') || (w.boundaries.is_some() && value.contains('%'))
}
