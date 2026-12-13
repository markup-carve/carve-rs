//! Sibling correspondence and insertion-gap planning for tree merge.

use super::{Value, identity, walk_nodes};
use std::collections::{HashMap, HashSet};

pub(super) fn duplicate_identity(root: &mut Value) -> bool {
    let mut ids = HashSet::new();
    let mut duplicate = false;
    walk_nodes(root, |node| {
        if let Some(id) = node.get("id").and_then(Value::as_str)
            && !ids.insert(id.to_owned())
        {
            duplicate = true;
        }
    });
    duplicate
}

pub(super) fn monotone(order: &[usize]) -> bool {
    order.windows(2).all(|pair| pair.first() < pair.get(1))
}

pub(super) fn moved_members(order: &[usize], base_len: usize) -> Vec<bool> {
    let mut moved = vec![false; base_len];
    let mut largest = None;
    for &index in order {
        if largest.is_some_and(|previous| index < previous)
            && let Some(slot) = moved.get_mut(index)
        {
            *slot = true;
        }
        largest = Some(largest.map_or(index, |previous: usize| previous.max(index)));
    }
    let mut smallest = None;
    for &index in order.iter().rev() {
        if smallest.is_some_and(|following| index > following)
            && let Some(slot) = moved.get_mut(index)
        {
            *slot = true;
        }
        smallest = Some(smallest.map_or(index, |following: usize| following.min(index)));
    }
    moved
}

pub(super) fn sequence(map: &[Option<usize>], len: usize) -> Vec<usize> {
    let mut order = vec![None; len];
    for (base, side) in map.iter().enumerate() {
        if let Some(side) = side
            && let Some(slot) = order.get_mut(*side)
        {
            *slot = Some(base);
        }
    }
    order.into_iter().flatten().collect()
}

pub(super) fn mapping(base: &[Value], side: &[Value]) -> Matching {
    let mut matcher = Matcher {
        matched: vec![None; base.len()],
        used: vec![false; side.len()],
        ambiguous_at: None,
    };
    let by_id: HashMap<_, _> = side
        .iter()
        .enumerate()
        .filter_map(|(at, node)| identity(node).map(|id| (id, at)))
        .collect();
    let mut exact = HashMap::<String, (usize, usize)>::new();
    for (at, node) in side.iter().enumerate() {
        let key = node.to_string();
        let entry = exact.entry(key).or_insert((at, 0));
        entry.1 += 1;
    }
    for (at, node) in base.iter().enumerate() {
        if let Some(&next) = identity(node).and_then(|id| by_id.get(id)) {
            matcher.pair(at, next);
        }
    }
    for (at, node) in base.iter().enumerate() {
        if matcher.matched.get(at).is_some_and(Option::is_some) {
            continue;
        }
        if let Some(&(next, 1)) = exact.get(&node.to_string()) {
            matcher.pair(at, next);
        }
    }
    matcher.match_unmatched_segments();
    Matching {
        map: matcher.matched,
        ambiguous_at: matcher.ambiguous_at,
    }
}

pub(super) struct Matching {
    pub(super) map: Vec<Option<usize>>,
    pub(super) ambiguous_at: Option<usize>,
}

struct Matcher {
    matched: Vec<Option<usize>>,
    used: Vec<bool>,
    ambiguous_at: Option<usize>,
}

impl Matcher {
    fn pair(&mut self, base: usize, side: usize) {
        if let (Some(slot), Some(occupied)) = (self.matched.get_mut(base), self.used.get_mut(side))
            && slot.is_none()
            && !*occupied
        {
            *slot = Some(side);
            *occupied = true;
        }
    }

    fn match_unmatched_segments(&mut self) {
        let anchors: Vec<_> = self
            .matched
            .iter()
            .enumerate()
            .filter_map(|(base, side)| side.map(|side| (base, side)))
            .collect();
        if !monotone(&anchors.iter().map(|(_, side)| *side).collect::<Vec<_>>()) {
            return;
        }
        let (mut base_start, mut side_start) = (0, 0);
        for (base_end, side_end) in anchors
            .into_iter()
            .chain([(self.matched.len(), self.used.len())])
        {
            if base_end >= base_start
                && side_end >= side_start
                && base_end - base_start == side_end - side_start
            {
                for offset in 0..base_end - base_start {
                    self.pair(base_start + offset, side_start + offset);
                }
            } else if base_end > base_start && side_end > side_start {
                self.ambiguous_at.get_or_insert(base_start);
            }
            base_start = base_end + 1;
            side_start = side_end + 1;
        }
    }
}

/// Repeated sibling values without host identity whose pairing is a guess (C2-T-064): a revision holds more
/// copies than the base, or two base copies have no shared exact anchor between them and do not stay in place.
pub(super) fn ambiguous_duplicates(base: &[Value], ours: &[Value], theirs: &[Value]) -> bool {
    if base == ours || base == theirs {
        return false;
    }
    let counts = SiblingCounts::new(base, ours, theirs);
    let stable = counts.stable(base, ours, theirs);
    let anchors = counts.anchor_prefix();
    let anchored_between = |first: usize, last: usize| anchors.get(last) > anchors.get(first + 1);
    let mut seen = HashMap::<&str, usize>::new();
    for (at, (node, key)) in base.iter().zip(&counts.keys).enumerate() {
        if identity(node).is_some() {
            continue;
        }
        if counts.extra_copy(key) {
            return true;
        }
        if let Some(&prior) = seen.get(key.as_str())
            && !anchored_between(prior, at)
            && stable.get(key.as_str()) != Some(&true)
        {
            return true;
        }
        seen.insert(key, at);
    }
    false
}

/// Exact-value occurrence counts of one sibling list in the base and both revisions.
struct SiblingCounts {
    keys: Vec<String>,
    base: HashMap<String, usize>,
    ours: HashMap<String, usize>,
    theirs: HashMap<String, usize>,
}

impl SiblingCounts {
    fn new(base: &[Value], ours: &[Value], theirs: &[Value]) -> Self {
        Self {
            keys: base.iter().map(Value::to_string).collect(),
            base: signature_counts(base),
            ours: signature_counts(ours),
            theirs: signature_counts(theirs),
        }
    }

    fn count(counts: &HashMap<String, usize>, key: &str) -> usize {
        counts.get(key).copied().unwrap_or(0)
    }

    fn extra_copy(&self, key: &str) -> bool {
        let copies = Self::count(&self.base, key);
        Self::count(&self.ours, key) > copies || Self::count(&self.theirs, key) > copies
    }

    fn unique_everywhere(&self, key: &str) -> bool {
        Self::count(&self.base, key) == 1
            && Self::count(&self.ours, key) == 1
            && Self::count(&self.theirs, key) == 1
    }

    /// Prefix counts of base positions whose value is unique in all three lists.
    fn anchor_prefix(&self) -> Vec<usize> {
        let mut prefix = vec![0];
        let mut total = 0;
        for key in &self.keys {
            total += usize::from(self.unique_everywhere(key));
            prefix.push(total);
        }
        prefix
    }

    /// Whether every base copy of a value stays at its index in both revisions.
    fn stable<'k>(
        &'k self,
        base: &[Value],
        ours: &[Value],
        theirs: &[Value],
    ) -> HashMap<&'k str, bool> {
        let mut stable = HashMap::new();
        for (at, (node, key)) in base.iter().zip(&self.keys).enumerate() {
            let kept = ours.get(at) == Some(node) && theirs.get(at) == Some(node);
            *stable.entry(key.as_str()).or_insert(true) &= kept;
        }
        stable
    }
}

fn signature_counts(items: &[Value]) -> HashMap<String, usize> {
    let mut counts = HashMap::new();
    for item in items {
        *counts.entry(item.to_string()).or_insert(0) += 1;
    }
    counts
}

pub(super) fn cross_gap_collision(ours: &[Vec<Value>], theirs: &[Vec<Value>]) -> Option<usize> {
    let mut by_id = HashMap::<&str, (usize, &Value)>::new();
    for (gap, nodes) in ours.iter().enumerate() {
        for node in nodes {
            if let Some(id) = identity(node) {
                by_id.insert(id, (gap, node));
            }
        }
    }
    for (gap, nodes) in theirs.iter().enumerate() {
        for node in nodes {
            if let Some((our_gap, ours)) = identity(node).and_then(|id| by_id.get(id))
                && (*our_gap != gap || *ours != node)
            {
                return Some(*our_gap);
            }
        }
    }
    None
}

pub(super) fn insertion_gaps(
    side: &[Value],
    map: &[Option<usize>],
    base_len: usize,
) -> Vec<Vec<Value>> {
    let mut out = vec![Vec::new(); base_len + 1];
    let mut reverse = vec![None; side.len()];
    for (base, at) in map.iter().enumerate() {
        if let Some(at) = at
            && let Some(slot) = reverse.get_mut(*at)
        {
            *slot = Some(base);
        }
    }
    let mut current_gap = 0;
    for (at, node) in side.iter().enumerate() {
        if let Some(base) = reverse.get(at).copied().flatten() {
            current_gap = base + 1;
        } else if let Some(gap) = out.get_mut(current_gap) {
            gap.push(node.clone());
        }
    }
    out
}

/// Base gaps, ascending, of insertions whose anchors the other side separates by a move (C2-T-064). Each
/// revision is its base-to-side map and its length.
pub(super) fn displaced_gaps(
    ours: (&[Option<usize>], usize),
    theirs: (&[Option<usize>], usize),
) -> Vec<Option<usize>> {
    let mut gaps = displaced_side(ours, theirs);
    gaps.extend(displaced_side(theirs, ours));
    gaps.sort_unstable();
    gaps.dedup();
    gaps.into_iter().map(Some).collect()
}

/// Anchors are the nearest base siblings both revisions keep, or the list edge (`None`); a moving `other` must
/// keep them adjacent.
fn displaced_side(
    (map, side_len): (&[Option<usize>], usize),
    (other, other_len): (&[Option<usize>], usize),
) -> Vec<usize> {
    let other_order = sequence(other, other_len);
    if monotone(&other_order) {
        return Vec::new();
    }
    let common: Vec<usize> = other_order
        .into_iter()
        .filter(|&base| map.get(base).copied().flatten().is_some())
        .collect();
    let mut follower: HashMap<Option<usize>, Option<usize>> =
        HashMap::from([(None, common.first().copied())]);
    for (at, &base) in common.iter().enumerate() {
        follower.insert(Some(base), common.get(at + 1).copied());
    }
    let mut reverse = vec![None; side_len];
    for (base, at) in map.iter().enumerate() {
        if let Some(slot) = at.and_then(|at| reverse.get_mut(at)) {
            *slot = Some(base);
        }
    }
    let mut displaced = Vec::new();
    let mut pending = Vec::new();
    let mut anchor = None;
    let mut gap = 0;
    for matched in reverse {
        let Some(base) = matched else {
            pending.push(gap);
            continue;
        };
        gap = base + 1;
        if other.get(base).copied().flatten().is_none() {
            continue;
        }
        if follower.get(&anchor).copied().flatten() != Some(base) {
            displaced.append(&mut pending);
        }
        pending.clear();
        anchor = Some(base);
    }
    if follower.get(&anchor).copied().flatten().is_some() {
        displaced.append(&mut pending);
    }
    displaced
}
