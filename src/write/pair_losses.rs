//! C2-W-117: a form of a pair stands only where it reports nothing that the first spelling of the group keeps.

use super::node::{for_each_slot, id};
use super::state::Loss;
use crate::hash::AddrSet;
use crate::view::Arr;
use std::collections::HashSet;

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

    /// Whether the first spelling has each of `losses`, or loses the whole node around it.
    pub(super) fn cover(&self, losses: &[Loss]) -> bool {
        losses.iter().all(|loss| {
            self.places.contains(&(loss.node, loss.step.clone()))
                || loss.node.is_some_and(|node| self.lost.contains(&node))
        })
    }
}
