//! C2-W-117: a form of a pair stands only where its reports are true to the first spelling of the group: none is new, and
//! one goes only with its loss.

use super::groups::node_key;
use super::node::{for_each_slot, id};
use super::state::Loss;
use crate::hash::{AddrMap, AddrSet};
use crate::view::Arr;
use std::collections::HashSet;

/// The losses of the first spelling of a group.
pub(super) struct KnownLosses {
    places: HashSet<(usize, Option<String>)>,
    /// The nodes that are lost whole, with all below them.
    lost: AddrSet<usize>,
    /// The [`node_key`] of each reported node.
    keys: AddrMap<usize, u64>,
}

impl KnownLosses {
    pub(super) fn of(losses: &[Loss], group: Arr<'_>) -> Self {
        let places: HashSet<_> = (losses.iter())
            .filter_map(|loss| Some((loss.node?, loss.step.clone())))
            .collect();
        let reported: AddrSet<_> = places.iter().map(|(node, _)| *node).collect();
        let mut keys = AddrMap::default();
        let mut lost = AddrSet::default();
        let mut pending = vec![(group, false)];
        while let Some((nodes, is_below)) = pending.pop() {
            for (at, node) in nodes.iter().enumerate() {
                let mut is_lost = is_below;
                if reported.contains(&id(node)) {
                    keys.insert(id(node), node_key(nodes, at));
                    is_lost |= places.contains(&(id(node), None));
                }
                if is_lost {
                    lost.insert(id(node));
                }
                for_each_slot(node, false, &mut |slot, _, _| pending.push((slot, is_lost)));
            }
        }
        Self { places, lost, keys }
    }

    /// Whether the first spelling has each of `losses`, or loses the whole node around it, and whether each node that
    /// `losses` no longer names `reads_back`, by its identity and its key.
    pub(super) fn allow(&self, losses: &[Loss], reads_back: impl Fn(usize, u64) -> bool) -> bool {
        let mut left: HashSet<_> = self
            .places
            .iter()
            .map(|(node, step)| (*node, step))
            .collect();
        for loss in losses {
            let Some(node) = loss.node else {
                return false;
            };
            if !left.remove(&(node, &loss.step)) && !self.lost.contains(&node) {
                return false;
            }
        }
        (left.into_iter())
            .all(|(node, _)| (self.keys.get(&node)).is_some_and(|key| reads_back(node, *key)))
    }

    /// Whether `losses` name each of `pairs` that the first spelling names, by itself or by a node around it.
    pub(super) fn still_names(
        &self,
        losses: &[Loss],
        group: Arr<'_>,
        mut pairs: impl Iterator<Item = usize>,
    ) -> bool {
        let named = Self::of(losses, group).lost;
        pairs.all(|pair| !self.lost.contains(&pair) || named.contains(&pair))
    }
}
