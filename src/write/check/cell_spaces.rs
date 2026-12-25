//! C2-L-035: a pipe table cell has no soft break, so the comparison reads a space in its place.

use super::super::inline::{IN_CELL, is_line_comment, without_breaks_around};
use super::super::node::{N, id};
use super::super::state::Writer;
use super::{Check, Meeting};
use crate::ast::NodeKind;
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
        && (c.flags & IN_CELL != 0 || c.meeting == Meeting::ByPlace && w.is_lost(*node))
}
