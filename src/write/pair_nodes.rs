//! What else of a group its parse holds at its place, so a raw value with the same content never makes up for a node that
//! another form of a pair loses.

use super::groups::node_key;
use super::node::{for_each_slot, span};
use super::pair_spans::is_pair;
use crate::view::{Arr, V};
use std::collections::HashSet;
use std::ops::Range;

/// The keys of the nodes in a group besides emphasis and strong.
pub(super) struct Content(HashSet<u64>);

/// The nodes of a parse whose keys a [`Content`] holds, each with its offset in the source. Backslashes and the delimiters
/// of pairs do not count, so the offset is the same in every form of the group.
pub(super) struct ReadNodes(HashSet<(u64, usize)>);

fn each_other_node<'t>(nodes: Arr<'t>, visit: &mut dyn FnMut(V<'t>, u64)) {
    let mut pending = vec![nodes];
    while let Some(nodes) = pending.pop() {
        for (at, node) in nodes.iter().enumerate() {
            if !is_pair(node) {
                visit(node, node_key(nodes, at));
            }
            for_each_slot(node, false, &mut |slot, _, _| pending.push(slot));
        }
    }
}

impl Content {
    pub(super) fn of(group: Arr<'_>) -> Self {
        let mut keys = HashSet::new();
        each_other_node(group, &mut |_, key| {
            keys.insert(key);
        });
        Self(keys)
    }

    /// The nodes of `parsed`, the parse of `source` with the `delimiters` of its pairs.
    pub(super) fn read_in(
        &self,
        parsed: Arr<'_>,
        source: &str,
        delimiters: impl Iterator<Item = Range<usize>>,
    ) -> ReadNodes {
        let mut found = Vec::new();
        each_other_node(parsed, &mut |node, key| {
            if self.0.contains(&key)
                && let Some((start, _)) = span(node)
            {
                found.push((start, key));
            }
        });
        found.sort_unstable();
        let mut counts: Vec<bool> = source.bytes().map(|byte| byte != b'\\').collect();
        for delimiter in delimiters {
            if let Some(signs) = counts.get_mut(delimiter) {
                signs.fill(false);
            }
        }
        let (mut at, mut offset) = (0, 0);
        let placed = found.into_iter().map(|(start, key)| {
            let between = counts.get(at..start).unwrap_or_default();
            offset += between.iter().filter(|counts| **counts).count();
            at = start;
            (key, offset)
        });
        ReadNodes(placed.collect())
    }
}

impl ReadNodes {
    /// Whether each node of `other` is read here too.
    pub(super) fn hold_all_of(&self, other: &Self) -> bool {
        other.0.is_subset(&self.0)
    }
}
