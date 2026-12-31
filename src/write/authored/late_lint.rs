//! The lint pass of a group with a loss, which waits where the authored blocks would replace all that it writes.

use super::super::compare::count_read;
use super::super::node::{self, N, id};
use super::super::repair::SavedGroup;
use super::super::state::{NoteRepair, Writer};
use super::super::{GroupReads, group_source, lint_marks};
use super::failed_caption::{caption_leaf, misreads_caption};
use super::{authored_leaves, differs_in_escapes, take_authored_blocks};
use crate::ast::NodeKind;
use crate::hash::AddrSet;
use crate::view::Arr;
use crate::write::node::kind;
use std::collections::HashSet;

/// Whether the authored blocks are the next step that can change the group, and read back only where each text of the
/// group is written as authored. The escapes of the lint pass then change neither the outcome nor the kept spelling.
pub(in crate::write) fn lint_waits(
    w: &Writer<'_>,
    group: Arr<'_>,
    (first, reported): (bool, usize),
    cache: GroupReads<'_>,
) -> bool {
    if w.sp.losses.len() == reported
        || w.tree_refs
        || w.beside_note.repair == NoteRepair::Rows
        || w.lines.iter().any(|line| line.contains('\r'))
        || !differs_in_escapes(w, group)
    {
        return false;
    }
    // These take their source first, and the group reads back with a caption among them only from the last one on.
    let failing = failing_leaves(w, group, reported);
    if failing.iter().any(|leaf| node::title(*leaf).is_some()) || holds_text_beside(group, &failing)
    {
        return false;
    }
    match failing.as_slice() {
        [] => false,
        [_] => true,
        [.., last] => {
            caption_leaf(group) == Some(id(*last)) && misreads_caption(w, (group, first), cache)
        }
    }
}

/// [`take_authored_blocks`] for a group whose lint pass waited. Where no authored form reads back, the group is as
/// before and takes both steps in their order. True where the group takes an authored form.
pub(in crate::write) fn take_authored_before_lint<'t>(
    w: &mut Writer<'t>,
    (doc, group): (N<'t>, Arr<'t>),
    (first, reported): (bool, usize),
    cache: GroupReads<'_>,
) -> bool {
    let saved = SavedGroup::new(w, group);
    let losses = w.sp.losses.len();
    // The read that the lint pass takes stays part of the work budget (C2-W-133).
    count_read(w, &group_source(w, first));
    if take_authored_blocks(w, (doc, group), (first, reported), cache) {
        return true;
    }
    saved.restore(w, losses, group);
    lint_marks::finish(w, group, first, cache, true);
    take_authored_blocks(w, (doc, group), (first, reported), cache)
}

/// The leaf blocks of `group` that hold a loss behind `reported` or stand below one.
fn failing_leaves<'t>(w: &Writer<'_>, group: Arr<'t>, reported: usize) -> Vec<N<'t>> {
    let losses = w.sp.losses.get(reported..).unwrap_or_default().iter();
    let lost: HashSet<usize> = losses
        .filter_map(|loss| loss.node)
        .filter(|node| !w.sources.is_never_read(*node))
        .collect();
    authored_leaves(group, Some(&lost))
}

/// Whether a text of `group` stands outside `leaves`.
fn holds_text_beside(group: Arr<'_>, leaves: &[N<'_>]) -> bool {
    let leaves: AddrSet<usize> = leaves.iter().map(|leaf| id(*leaf)).collect();
    let mut pending: Vec<N<'_>> = group.iter().collect();
    while let Some(node) = pending.pop() {
        if kind(node) == NodeKind::Text {
            return true;
        }
        if !leaves.contains(&id(node)) {
            node::for_each_slot(node, false, &mut |slot, _, _| pending.extend(slot.iter()));
        }
    }
    false
}
