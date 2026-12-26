//! C2-L-035: a pipe table cell has no soft break, so the comparison reads a space in its place.

use super::super::inline::{IN_CELL, is_line_comment, without_breaks_around};
use super::super::node::{N, children, for_each_slot, id, text};
use super::super::state::Writer;
use super::Check;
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

/// Whether no spelling of `group` counts as read back, since a cell holds a soft break that is reported as lost. False
/// also where that is not certain: a group that misses only line ends, a CR or a no-break space, counts as read back
/// (C2-W-016, C2-W-022), an extension can read back as other nodes (C2-X-023), and behind a line comment a row gives the
/// break back (C2-L-021). The report of joined texts reads which comments each spelling opens (carve-rs#6339).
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
                let is_lost = |child| kind(child) == NodeKind::SoftBreak && w.is_lost(child);
                found = found || children(node).iter().any(is_lost);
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

/// Whether `value` holds a CR or, where the edges of the spelling are recorded, a percent sign that can open a comment.
fn may_end_line(w: &Writer<'_>, value: &str) -> bool {
    value.contains('\r') || (w.boundaries.is_some() && value.contains('%'))
}
