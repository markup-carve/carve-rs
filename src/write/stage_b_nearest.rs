//! C2-W-117: a loss that every spelling has keeps the group from reading back, but it is no reason to give up the escapes
//! of the texts beside it.

use super::super::groups::loses_less;
use super::super::node::{N, children, for_each_slot};
use super::super::repair::SavedGroup;
use super::super::state::Writer;
use super::super::{GroupReads, group_source};
use super::budget_covers;
use super::sign_key::SignKey;
use super::signs::{escaped_form, keep_field_losses};
use crate::view::Arr;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

/// Takes the `nearest` spelling of the plain fallback where a text of the settled one reads back as a sign of smart
/// punctuation and the group keeps more nodes in the other. The steps before this one repair text that reads back as
/// markup, with fewer escapes. The step is optional, so a spent budget (C2-W-133) refuses nothing.
pub(in crate::write) fn take_nearest<'t>(
    w: &mut Writer<'t>,
    (doc, group, first): (N<'t>, Arr<'t>, bool),
    reported: usize,
    reads: GroupReads<'_>,
    nearest: SavedGroup<'t>,
) {
    let before = w.sp.losses.get(reported..).unwrap_or_default().to_vec();
    if before.is_empty() || before.iter().any(|loss| loss.code == "writer-refused") {
        return;
    }
    let source = group_source(w, first);
    if !budget_covers(w, source.len()) || !reads_a_new_sign(w, group, source.clone(), reads) {
        return;
    }
    let settled = SavedGroup::new(w, group);
    nearest.restore(w, reported, group);
    let is_nearer = {
        let nearer = (group_source(w, first), 0);
        loses_less(w, group, nearer, (source, 0), reads)
    };
    if is_nearer {
        // The new spelling reports what it leaves out itself.
        for loss in &before {
            if let Some(node) = loss.node {
                w.sp.lost.remove_place(node, loss.place());
            }
        }
        if escaped_form(w, (doc, group, first), reported, reads).is_some() {
            keep_field_losses(w, &before, reported);
            return;
        }
    }
    settled.restore(w, reported, group);
    w.sp.losses.extend(before);
}

/// Whether the parse of `source` holds a sign that `group` does not have there.
fn reads_a_new_sign(
    w: &mut Writer<'_>,
    group: Arr<'_>,
    source: String,
    reads: GroupReads<'_>,
) -> bool {
    let mut signs = HashMap::new();
    reads.read(w, source, |_, parsed| {
        count_signs(children(parsed), 1, &mut signs);
    });
    if signs.is_empty() {
        return false;
    }
    count_signs(group, -1, &mut signs);
    signs.values().any(|count| *count > 0)
}

fn count_signs(nodes: Arr<'_>, step: i64, signs: &mut HashMap<u64, i64>) {
    let mut pending = vec![nodes];
    while let Some(nodes) = pending.pop() {
        for (at, node) in nodes.iter().enumerate() {
            if let Some(key) = SignKey::of(nodes, at) {
                let mut hasher = DefaultHasher::new();
                key.hash(&mut hasher);
                *signs.entry(hasher.finish()).or_default() += step;
            }
            for_each_slot(node, false, &mut |slot, _, _| pending.push(slot));
        }
    }
}
