//! C2-W-117: the losses of a pair written in its other form. Those that its parse disproves go, and one that the first
//! spelling does not have refuses the form.

use super::node::{N, attrs, for_each_slot, id};
use super::pair_spans::{Fit, subtree_hashes, tree_hash};
use super::state::{Loss, Writer};
use crate::hash::{AddrMap, AddrSet};
use crate::view::{Arr, V};
use std::collections::{HashMap, HashSet};

/// The losses of the first spelling of a group.
pub(super) struct KnownLosses {
    places: HashSet<(Option<usize>, Option<String>)>,
    /// The nodes that are lost whole, with all below them.
    lost: AddrSet<usize>,
}

impl KnownLosses {
    pub(super) fn of(losses: &[Loss], group: Arr<'_>) -> Self {
        let whole: AddrSet<_> = (losses.iter())
            .filter(|loss| loss.step.is_none())
            .filter_map(|loss| loss.node)
            .collect();
        let mut lost = AddrSet::default();
        let mut pending: Vec<_> = group.iter().map(|node| (node, false)).collect();
        while let Some((node, is_lost)) = pending.pop() {
            let is_lost = is_lost || whole.contains(&id(node));
            if is_lost {
                lost.insert(id(node));
            }
            for_each_slot(node, false, &mut |slot, _, _| {
                pending.extend(slot.iter().map(|inner| (inner, is_lost)));
            });
        }
        let places = losses.iter().map(|loss| (loss.node, loss.step.clone()));
        Self {
            places: places.collect(),
            lost,
        }
    }

    pub(super) fn cover(&self, losses: &[Loss]) -> bool {
        losses.iter().all(|loss| {
            self.places.contains(&(loss.node, loss.step.clone()))
                || loss.node.is_some_and(|node| self.lost.contains(&node))
        })
    }
}

/// Drops the losses behind `reported` of nodes that `parsed` holds unchanged and of attributes that a whole pair
/// keeps. Returns whether one went.
pub(super) fn drop_disproved(
    w: &mut Writer<'_>,
    group: Arr<'_>,
    reported: usize,
    parsed: V<'_>,
    fits: &AddrMap<usize, Fit>,
) -> bool {
    let losses = w.sp.losses.get(reported..).unwrap_or_default();
    let wanted: AddrSet<_> = losses.iter().filter_map(|loss| loss.node).collect();
    let mut counts: HashMap<u64, i64> = HashMap::new();
    let mut nodes: AddrMap<usize, (N<'_>, u64)> = AddrMap::default();
    for node in group {
        subtree_hashes(node, &mut |inner, hash| {
            *counts.entry(hash).or_default() -= 1;
            if wanted.contains(&id(inner)) {
                nodes.insert(id(inner), (inner, hash));
            }
        });
    }
    subtree_hashes(parsed, &mut |_, hash| {
        *counts.entry(hash).or_default() += 1;
    });
    let is_disproved = |loss: &Loss| {
        let Some((node, hash)) = loss.node.and_then(|node| nodes.get(&node)) else {
            return false;
        };
        match loss.step.as_deref() {
            None => counts.get(hash).is_some_and(|count| *count >= 0),
            Some(step) => {
                step.starts_with("/attrs")
                    && (fits.get(&id(*node))).is_some_and(|fit| {
                        fit.is_whole && fit.attrs == attrs(*node).map_or(0, tree_hash)
                    })
            }
        }
    };
    let (gone, kept): (Vec<_>, Vec<_>) =
        (w.sp.losses.split_off(reported).into_iter()).partition(is_disproved);
    w.sp.losses.extend(kept);
    for loss in &gone {
        if let Some(node) = loss.node {
            w.sp.lost.remove_place(node, loss.place());
        }
    }
    !gone.is_empty()
}
