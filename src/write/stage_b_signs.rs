//! C2-W-090: signs of the tree that the text before them joins to a longer run.

use super::super::check::{Check, later_closers};
use super::super::node::{N, dash_width, for_each_slot, id, kind, text};
use super::super::smart::source;
use super::super::state::{Loss, Writer};
use super::super::{
    GroupReads, Round, SavedGroup, blocks, compare_group, escape_kinds, reset_lines,
};
use super::{fits_budget, losses::report_losses, narrow_losses};
use crate::ast::{Node, NodeKind};
use crate::view::{Arr, V};
use std::collections::HashSet;

/// One bar more than the longest arrow has decides whether a run stays text (C2-I-115).
const HEAD_MAX: usize = 4;

/// The backslashes of the signs, and the round for the text run that the first of them leaves on its own.
const MAX_ROUNDS: usize = 4;

/// The last character of each text below `group` that joins the sign behind it to a run longer than an arrow. Such a
/// run is no construct, so no parse of it reports an opener.
pub(super) fn head_repairs<'t>(w: &mut Writer<'t>, group: Arr<'t>) -> Vec<(N<'t>, usize)> {
    let mut repairs = Vec::new();
    let mut pending: Vec<_> = group.iter().collect();
    while let Some(node) = pending.pop() {
        for_each_slot(node, false, &mut |slot, _, _| {
            for (at, child) in slot.iter().enumerate() {
                if kind(child) != NodeKind::Text {
                    pending.push(child);
                } else if joined_head(w, text(child), slot.from(at + 1).iter()).is_some() {
                    repairs.push((child, text(child).len() - 1));
                }
            }
        });
    }
    repairs
}

/// The number of signs at the start of `nodes` that the text `value` before them joins to a run that stays text.
pub(in crate::write) fn joined_head<'t>(
    w: &mut Writer<'_>,
    value: &str,
    mut nodes: impl Iterator<Item = N<'t>>,
) -> Option<usize> {
    let head = run_head(value);
    let first = nodes.next().filter(|_| !head.is_empty())?;
    if kind(first) != NodeKind::SmartPunctuation {
        return None;
    }
    let mut spelled = format!("{head}{}", source(first));
    let mut count = 1;
    if dash_width(first).is_some() {
        for dash in nodes.take_while(|n| dash_width(*n).is_some()) {
            spelled.push_str(source(dash));
            count += 1;
        }
    }
    w.work_chars = w.work_chars.saturating_add(spelled.len());
    let arena = crate::Arena::for_input(&spelled);
    let read = crate::inline::parse_bare(&spelled, &arena);
    let joins = matches!(read.first(), Some(Node::Text(start)) if start.value.len() > head.len());
    joins.then_some(count)
}

/// The end of `value` that the run of a sign behind it takes in: hyphens or equals signs, a `<` before them, or a
/// `<` alone.
fn run_head(value: &str) -> &str {
    let bytes = value.as_bytes();
    let window = bytes.len().saturating_sub(HEAD_MAX);
    let mut start = bytes.len();
    if let Some(&bar) = bytes.last().filter(|b| matches!(b, b'-' | b'=')) {
        while start > window && bytes.get(start - 1) == Some(&bar) {
            start -= 1;
        }
    }
    if start > window && bytes.get(start - 1) == Some(&b'<') {
        start -= 1;
    }
    value.get(start..).unwrap_or_default()
}

/// C2-W-117: the group did not read back and keeps a loss. No bare joined sign reads back, reported or not, so the form
/// with each of them escaped replaces it unless that form reports more losses. The form is optional, so a spent budget
/// (C2-W-133) refuses nothing.
pub(in crate::write) fn spell_joined_signs<'t>(
    w: &mut Writer<'t>,
    (doc, group, first): (N<'t>, Arr<'t>, bool),
    reported: usize,
    reads: GroupReads<'_>,
) {
    let before = w.sp.losses.get(reported..).unwrap_or_default().to_vec();
    if before.iter().any(|loss| loss.code == "writer-refused") {
        return;
    }
    let mut heads = head_repairs(w, group);
    heads.retain(|(node, at)| !w.escapes_of(*node).contains(at));
    if heads.is_empty() {
        return;
    }
    let saved = SavedGroup::new(w, group);
    for (node, at) in heads {
        w.add_escape(node, at);
    }
    if let Some(reads_back) = escaped_form(w, (doc, group, first), reported, reads) {
        if !reads_back {
            keep_field_losses(w, &before, reported);
        }
        if w.sp.losses.len() - reported <= before.len() {
            return;
        }
    }
    saved.restore(w, reported, group);
    w.sp.losses.extend(before);
}

/// A comparison that stops at another loss does not see every field, so a field reported before stays reported. The
/// value of a text is left out: the lost sign itself can be what moved it.
pub(super) fn keep_field_losses(w: &mut Writer<'_>, before: &[Loss], reported: usize) {
    let again: HashSet<_> =
        w.sp.losses
            .iter()
            .skip(reported)
            .map(|loss| (loss.node, loss.step.clone()))
            .collect();
    let kept = before.iter().filter(|loss| {
        loss.code == "field-unspellable"
            && loss.step.as_deref() != Some("/value")
            && !again.contains(&(loss.node, loss.step.clone()))
            && loss
                .node
                .is_some_and(|node| w.sp.lost.insert(node, loss.place()))
    });
    let kept: Vec<_> = kept.cloned().collect();
    w.sp.losses.splice(reported..reported, kept);
}

/// Writes the group and reports its losses. Returns whether it reads back, or `None` where the budget is spent.
pub(super) fn escaped_form<'t>(
    w: &mut Writer<'t>,
    (doc, group, first): (N<'t>, Arr<'t>, bool),
    reported: usize,
    reads: GroupReads<'_>,
) -> Option<bool> {
    let mut round = Round {
        chunks: reads.kept,
        reads: reads.reads,
        last: None,
        try_authored: false,
        source: None,
        equal: false,
        repeated: true,
    };
    for left in (0..MAX_ROUNDS).rev() {
        roll_back_losses(w, reported);
        reset_lines(w);
        blocks::write_blocks(w, group, "", 0, false);
        if !fits_budget(w, first) {
            return None;
        }
        let check = compare_group(w, doc, group, first, &mut round);
        if round.equal {
            break;
        }
        if left == 0 || !add_requested(w, group, &check, round.last) {
            report_losses(w, (doc, group), &check, &check, round.last, reported);
            narrow_losses(w, group, reported);
            break;
        }
    }
    Some(round.equal)
}

fn roll_back_losses(w: &mut Writer<'_>, reported: usize) {
    for loss in w.sp.losses.split_off(reported) {
        if let Some(node) = loss.node {
            w.sp.lost.remove_place(node, loss.place());
            w.sp.lost_keys.remove(&node);
        }
    }
}

/// The repairs a failed parse asks for, without the escapes of its constructs, which give a kind.
fn requested_escapes<'c, 't>(check: &'c Check<'t>) -> impl Iterator<Item = (N<'t>, usize)> + 'c {
    let constructs: HashSet<_> = check
        .constructs
        .iter()
        .map(|(node, at)| (id(*node), *at))
        .collect();
    check
        .escapes
        .iter()
        .copied()
        .filter(move |(node, at)| !constructs.contains(&(id(*node), *at)))
}

/// Adds the repairs, forms and kinds a failed parse asks for; false where it asks for nothing the candidate
/// lacks. A kind it reports newly is escaped at every potential opener of its leaf block (carve-js#6427).
fn add_requested<'t>(
    w: &mut Writer<'t>,
    group: Arr<'t>,
    failed: &Check<'t>,
    parsed: Option<V<'_>>,
) -> bool {
    // Read against the escapes the failed parse was written with, before this round adds any.
    let later = later_closers(w, failed, parsed, group);
    let mut added = false;
    let mut kinds = Check::seeded(&failed.constructs);
    escape_kinds(w, &mut kinds, group);
    for (node, at) in kinds
        .escapes
        .iter()
        .copied()
        .chain(requested_escapes(failed))
    {
        if w.escapes_of(node).binary_search(&at).is_err() {
            w.add_escape(node, at);
            added = true;
        }
    }
    for node in &failed.forms {
        if w.form(*node) == 0 {
            w.add_form(id(*node));
            added = true;
        }
    }
    for (node, at) in later {
        if w.escapes_of(node).binary_search(&at).is_err() {
            w.add_escape(node, at);
            added = true;
        }
    }
    added
}
