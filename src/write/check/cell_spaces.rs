//! C2-L-035: a pipe table cell has no soft break, so the comparison reads a space in its place.

use super::super::inline::{IN_CELL, is_line_comment, without_breaks_around};
use super::super::node::{N, attrs, id, text};
use super::super::state::Writer;
use super::{Check, Cursor};
use crate::ast::NodeKind;
use crate::view::Arr;
use crate::write::node::kind;
use std::borrow::Cow;

/// `es`, the content of `owner`, with the space that a cell writes in place of each soft break. The parse drops the
/// spaces at the ends of a cell. Behind a line comment the row ends instead (C2-L-021).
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
            *node = w.stand_in(*node, "soft_break", " ");
            w.lost_content.insert(id(*node), NodeKind::SoftBreak);
        }
    }
    Cow::Owned(spaced)
}

fn is_space(w: &Writer<'_>, c: &Check<'_>, es: &[N<'_>], at: usize) -> bool {
    let Some(node) = es.get(at).filter(|n| kind(**n) == NodeKind::SoftBreak) else {
        return false;
    };
    let before = at.checked_sub(1).and_then(|before| es.get(before));
    !before.is_some_and(|before| is_line_comment(*before))
        && (c.flags & IN_CELL != 0 || c.places.is_some() && w.is_lost(*node))
}

/// C2-W-117: a row of a cell drops the blanks at its start, so behind the space of a soft break there the comparison
/// goes on with the first character that the parse holds. Reports the texts that lose blanks of their own.
pub(super) fn skip_row_start<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    es: &[N<'t>],
    as_: Arr<'_>,
    at: &mut Cursor,
) {
    let before = at.i.checked_sub(1).and_then(|before| es.get(before));
    let starts_row = before.is_none_or(|node| kind(*node) == NodeKind::HardBreak);
    let is_space = |node: &N<'t>| w.lost_content.get(&id(*node)) == Some(&NodeKind::SoftBreak);
    if (at.vi, at.aj) != (0, 0) || !starts_row || c.flags & IN_CELL == 0 {
        return;
    }
    // A cell of a delimited table keeps its blanks.
    let first = as_.get(at.j).filter(|node| kind(*node) == NodeKind::Text);
    if first.is_some_and(|node| text(node).starts_with([' ', '\t'])) {
        return;
    }
    let (mut i, mut vi, mut spaces) = (at.i, 0, false);
    while let Some(node) = es.get(i) {
        if kind(*node) != NodeKind::Text || attrs(*node).is_some() {
            break;
        }
        let kept = text(*node).trim_start_matches([' ', '\t']);
        vi = text(*node).len() - kept.len();
        if !kept.is_empty() {
            break;
        }
        spaces |= is_space(node);
        vi = 0;
        i += 1;
    }
    if !spaces || i == es.len() {
        return;
    }
    let skipped = es.get(at.i..i + usize::from(vi > 0)).unwrap_or_default();
    for node in skipped.iter().filter(|node| !is_space(node)) {
        if !text(*node).is_empty() && !w.sp.lost.contains_place(id(*node), Some("value")) {
            c.losses.push((*node, Some("value".into())));
        }
    }
    (at.i, at.vi) = (i, vi);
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
