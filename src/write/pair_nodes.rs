//! What else of a group its parse holds at its place, so a raw value with the same content never makes up for a node that
//! another form of a pair loses.

use super::groups::node_key;
use super::node::{for_each_slot, id, kind, span};
use super::pair_places::Places;
use super::pair_spans::{Pair, is_pair};
use crate::ast::NodeKind;
use crate::hash::AddrMap;
use crate::view::Arr;
use std::collections::{HashMap, HashSet};

/// The key of a node and the pair that holds it, which keeps the text of a misread delimiter from passing for a node of
/// the tree elsewhere.
type Held = (u64, Option<usize>);

/// How often a group holds each node besides emphasis and strong.
pub(super) struct Content(HashMap<Held, usize>);

/// The nodes of a parse that a [`Content`] holds too.
#[derive(Default)]
pub(super) struct ReadNodes {
    /// A misread pair splits the text around it, so text counts by how often it is there.
    texts: HashMap<Held, usize>,
    /// The others with their offset in the source, which is the same in every form of the group: backslashes, spaces and
    /// the delimiters of pairs do not count.
    others: HashSet<(Held, usize)>,
}

impl Content {
    pub(super) fn of(group: Arr<'_>) -> Self {
        let mut counts = HashMap::new();
        let mut pending = vec![(group, None)];
        while let Some((nodes, pair)) = pending.pop() {
            for (at, node) in nodes.iter().enumerate() {
                let inside = if is_pair(node) {
                    Some(id(node))
                } else {
                    *counts.entry((node_key(nodes, at), pair)).or_default() += 1;
                    pair
                };
                for_each_slot(node, false, &mut |slot, _, _| pending.push((slot, inside)));
            }
        }
        Self(counts)
    }

    /// The nodes of `parsed`, the parse of `source` with `pairs` at their `places`.
    pub(super) fn read_in(
        &self,
        parsed: Arr<'_>,
        source: &str,
        pairs: &AddrMap<usize, Pair>,
        places: &Places<'_>,
    ) -> ReadNodes {
        let counts = counted(source, pairs, places);
        let mut around = places.around();
        let (mut at, mut offset) = (0, 0);
        let mut read = ReadNodes::default();
        for (start, key, is_text) in by_start(parsed) {
            let between = counts.get(at..start).unwrap_or_default();
            offset += between.iter().filter(|counts| **counts).count();
            at = start;
            let held = (key, around(start));
            let Some(most) = self.0.get(&held) else {
                continue;
            };
            if is_text {
                let count = read.texts.entry(held).or_default();
                *count = (*count + 1).min(*most);
            } else {
                read.others.insert((held, offset));
            }
        }
        read
    }
}

/// The start, the key and whether it is text of each node in `parsed` besides emphasis and strong.
fn by_start(parsed: Arr<'_>) -> Vec<(usize, u64, bool)> {
    let mut found = Vec::new();
    let mut pending = vec![parsed];
    while let Some(nodes) = pending.pop() {
        for (at, node) in nodes.iter().enumerate() {
            if !is_pair(node)
                && let Some((start, _)) = span(node)
            {
                found.push((start, node_key(nodes, at), kind(node) == NodeKind::Text));
            }
            for_each_slot(node, false, &mut |slot, _, _| pending.push(slot));
        }
    }
    found.sort_unstable();
    found
}

/// Which bytes of `source` count for an offset.
fn counted(source: &str, pairs: &AddrMap<usize, Pair>, places: &Places<'_>) -> Vec<bool> {
    let mut counts: Vec<bool> = source
        .bytes()
        .map(|byte| !matches!(byte, b'\\' | b' '))
        .collect();
    for (id, pair) in pairs {
        let place = places.0.get(id).map(|(_, place)| place.clone());
        let Some(counts) = place.and_then(|place| counts.get_mut(place)) else {
            continue;
        };
        // The last write can put a backslash into a delimiter, which does not count anyway.
        let len = pair.delimiter();
        let opener = counts.iter_mut().filter(|counts| **counts).take(len);
        opener.for_each(|sign| *sign = false);
        let closer = counts.iter_mut().rev().filter(|counts| **counts).take(len);
        closer.for_each(|sign| *sign = false);
    }
    counts
}

impl ReadNodes {
    /// Whether each node of `other` is read here too.
    pub(super) fn hold_all_of(&self, other: &Self) -> bool {
        other.others.is_subset(&self.others)
            && (other.texts.iter()).all(|(text, count)| self.texts.get(text) >= Some(count))
    }
}
