//! Sibling matching for the change summary: keys, stable moves and edit pairs.

use super::GEOMETRY;
use crate::api::Value;
use std::collections::{HashMap, HashSet};

/// Sibling pairing between an earlier and a later node array.
#[derive(Debug, Clone, Copy)]
pub(super) struct Match {
    pub(super) old: usize,
    pub(super) next: usize,
    pub(super) by_id: bool,
    pub(super) duplicate: bool,
}

impl Match {
    pub(super) const fn new(old: usize, next: usize, by_id: bool, duplicate: bool) -> Self {
        Self {
            old,
            next,
            by_id,
            duplicate,
        }
    }
}

/// An unmatched sibling with the facts edit pairing scores on.
pub(super) struct Indexed<'v> {
    pub(super) value: &'v Value,
    pub(super) index: usize,
    shape: String,
    content: Vec<u16>,
    pub(super) kind: Option<&'v str>,
}

impl<'v> Indexed<'v> {
    pub(super) fn new(value: &'v Value, index: usize) -> Self {
        Self {
            value,
            index,
            shape: structure(value).to_string(),
            content: text_content(value).encode_utf16().collect(),
            kind: value.get("type").and_then(Value::as_str),
        }
    }

    /// Shared prefix and suffix length of the text, plus one for the same shape.
    fn likeness(&self, after: &Self) -> usize {
        if self.kind.is_none() || self.kind != after.kind {
            return 0;
        }
        let (left, right) = (&self.content, &after.content);
        let prefix = left.iter().zip(right).take_while(|(a, b)| a == b).count();
        let suffix = left
            .iter()
            .skip(prefix)
            .rev()
            .zip(right.iter().skip(prefix).rev())
            .take_while(|(a, b)| a == b)
            .count();
        prefix + suffix + usize::from(self.shape == after.shape)
    }
}

#[derive(Debug, Clone, Copy)]
struct Candidate {
    old: usize,
    next: usize,
    score: usize,
}

/// One entry of the longest stable subsequence search.
#[derive(Debug, Clone, Copy, Default)]
struct StablePath {
    length: usize,
    fixed: usize,
    index: Option<usize>,
}

impl StablePath {
    const fn better(&self, other: &Self) -> bool {
        self.length > other.length || (self.length == other.length && self.fixed > other.fixed)
    }
}

fn text_content(value: &Value) -> String {
    match value {
        Value::Array(items) => items.iter().map(text_content).collect(),
        Value::Object(map) => match (map.get("type"), map.get("value")) {
            (Some(Value::String(kind)), Some(Value::String(text))) if kind == "text" => {
                text.clone()
            }
            _ => map.get("children").map_or_else(String::new, text_content),
        },
        _ => String::new(),
    }
}

/// The value with every scalar replaced by its JavaScript `typeof` name.
fn structure(value: &Value) -> Value {
    match value {
        Value::Array(items) => Value::Array(items.iter().map(structure).collect()),
        Value::Object(map) => Value::Object(
            map.iter()
                .filter(|(key, _)| !GEOMETRY.contains(&key.as_str()))
                .map(|(key, child)| {
                    let shaped = if key == "type" {
                        child.clone()
                    } else {
                        structure(child)
                    };
                    (key.clone(), shaped)
                })
                .collect(),
        ),
        Value::Null => Value::from("object"),
        Value::Bool(_) => Value::from("boolean"),
        Value::Number(_) => Value::from("number"),
        Value::String(_) => Value::from("string"),
    }
}

pub(super) fn counts<'k>(keys: impl Iterator<Item = &'k String>) -> HashMap<&'k str, usize> {
    let mut found = HashMap::new();
    for key in keys {
        *found.entry(key.as_str()).or_insert(0) += 1;
    }
    found
}

fn positions(keys: &[String]) -> HashMap<&str, Vec<usize>> {
    let mut found: HashMap<&str, Vec<usize>> = HashMap::new();
    for (index, key) in keys.iter().enumerate() {
        found.entry(key.as_str()).or_default().push(index);
    }
    found
}

/// Pairs equal keys in order when one array is the other with one entry added or removed.
pub(super) fn single_shift(old_keys: &[String], new_keys: &[String]) -> Option<Vec<Match>> {
    if old_keys.len().abs_diff(new_keys.len()) != 1 {
        return None;
    }
    let grew = new_keys.len() > old_keys.len();
    let mut matches = Vec::new();
    let (mut old, mut next, mut skipped) = (0, 0, false);
    while let (Some(left), Some(right)) = (old_keys.get(old), new_keys.get(next)) {
        if left == right {
            matches.push(Match::new(old, next, left.starts_with("id:"), true));
            old += 1;
            next += 1;
        } else if skipped {
            return None;
        } else {
            skipped = true;
            if grew {
                next += 1;
            } else {
                old += 1;
            }
        }
    }
    Some(matches)
}

/// Keeps the duplicate pairings that cross no other pairing.
fn non_crossing_duplicates(candidates: Vec<Match>, anchors: &[Match]) -> Vec<Match> {
    let mut ordered = candidates;
    ordered.extend_from_slice(anchors);
    ordered.sort_by_key(|pairing| pairing.old);
    let mut prefix = Vec::with_capacity(ordered.len());
    let mut highest = None;
    for pairing in &ordered {
        highest = highest.max(Some(pairing.next));
        prefix.push(highest);
    }
    let mut suffix: Vec<Option<usize>> = Vec::with_capacity(ordered.len());
    let mut lowest: Option<usize> = None;
    for pairing in ordered.iter().rev() {
        lowest = Some(lowest.map_or(pairing.next, |low| low.min(pairing.next)));
        suffix.push(lowest);
    }
    suffix.reverse();
    ordered
        .iter()
        .enumerate()
        .filter(|&(index, pairing)| {
            let before = index
                .checked_sub(1)
                .and_then(|at| prefix.get(at).copied().flatten());
            let after = suffix.get(index + 1).copied().flatten();
            pairing.duplicate
                && before.is_none_or(|high| high < pairing.next)
                && after.is_none_or(|low| low > pairing.next)
        })
        .map(|(_, pairing)| *pairing)
        .collect()
}

pub(super) fn paired_duplicates(
    old_keys: &[String],
    new_keys: &[String],
    anchors: &[Match],
) -> Vec<Match> {
    let old_positions = positions(old_keys);
    let new_positions = positions(new_keys);
    let mut candidates = Vec::new();
    for (key, olds) in &old_positions {
        let Some(nexts) = new_positions.get(key) else {
            continue;
        };
        if olds.len() < 2 || olds.len() != nexts.len() {
            continue;
        }
        candidates.extend(
            olds.iter()
                .zip(nexts)
                .map(|(&old, &next)| Match::new(old, next, false, true)),
        );
    }
    non_crossing_duplicates(candidates, anchors)
}

/// Prefix maxima of stable paths over earlier indexes (a Fenwick tree).
struct StableTree(Vec<StablePath>);

impl StableTree {
    /// The best path ending at an earlier index below `old`.
    fn best_before(&self, old: usize) -> StablePath {
        let mut prior = StablePath::default();
        let mut at = old;
        while let Some(entry) = at.checked_sub(1).and(self.0.get(at)) {
            if entry.better(&prior) {
                prior = *entry;
            }
            at -= at & at.wrapping_neg();
        }
        prior
    }

    fn offer(&mut self, old: usize, path: StablePath) {
        let mut at = old + 1;
        while let Some(entry) = self.0.get_mut(at) {
            if path.better(entry) {
                *entry = path;
            }
            at += at & at.wrapping_neg();
        }
    }
}

/// Matches whose position leaves the longest stable subsequence, by later index.
pub(super) fn moving_matches(matches: &[Match]) -> HashSet<usize> {
    let unique: Vec<&Match> = matches.iter().filter(|m| !m.duplicate).collect();
    let width = unique.iter().map(|m| m.old + 1).max().unwrap_or(0) + 1;
    let mut tree = StableTree(vec![StablePath::default(); width]);
    let mut previous = Vec::with_capacity(unique.len());
    let mut overall = StablePath::default();
    for (index, pairing) in unique.iter().enumerate() {
        let prior = tree.best_before(pairing.old);
        let current = StablePath {
            length: prior.length + 1,
            fixed: prior.fixed + usize::from(pairing.old == pairing.next),
            index: Some(index),
        };
        previous.push(prior.index);
        tree.offer(pairing.old, current);
        if current.better(&overall) {
            overall = current;
        }
    }
    let mut stable = HashSet::new();
    let mut cursor = overall.index;
    while let Some(index) = cursor {
        stable.insert(index);
        cursor = previous.get(index).copied().flatten();
    }
    unique
        .iter()
        .enumerate()
        .filter(|(index, _)| !stable.contains(index))
        .map(|(_, pairing)| pairing.next)
        .collect()
}

fn best_edit(
    old: &Indexed<'_>,
    by_index: &HashMap<usize, &Indexed<'_>>,
    shift: i64,
) -> Option<Candidate> {
    let mut best: Option<Candidate> = None;
    let mut tied = false;
    let base = i64::try_from(old.index).unwrap_or(i64::MAX);
    for center in [base, base + shift] {
        for delta in -3..=3 {
            let Some(next) = usize::try_from(center + delta)
                .ok()
                .and_then(|at| by_index.get(&at))
            else {
                continue;
            };
            let score = old.likeness(next);
            let top = best.map_or(0, |candidate| candidate.score);
            if score > top {
                best = Some(Candidate {
                    old: old.index,
                    next: next.index,
                    score,
                });
                tied = false;
            } else if score > 0 && score == top && best.is_some_and(|b| b.next != next.index) {
                tied = true;
            }
        }
    }
    if tied { None } else { best }
}

pub(super) fn edit_pairs(
    old_rest: &[&Indexed<'_>],
    new_rest: &[&Indexed<'_>],
    anchored: bool,
) -> Vec<Match> {
    if !anchored && old_rest.len() == new_rest.len() {
        return old_rest
            .iter()
            .zip(new_rest)
            .map(|(old, next)| Match::new(old.index, next.index, false, false))
            .collect();
    }
    let by_index: HashMap<usize, &Indexed<'_>> =
        new_rest.iter().map(|item| (item.index, *item)).collect();
    let shift =
        i64::try_from(new_rest.len()).unwrap_or(0) - i64::try_from(old_rest.len()).unwrap_or(0);
    let mut candidates: Vec<Candidate> = old_rest
        .iter()
        .filter_map(|old| {
            best_edit(old, &by_index, shift).filter(|best| {
                !(best.score <= 1 && !old.content.is_empty() && best.old != best.next)
            })
        })
        .collect();
    candidates.sort_by_key(|candidate| std::cmp::Reverse(candidate.score));
    let mut used = HashSet::new();
    candidates
        .into_iter()
        .filter(|candidate| used.insert(candidate.next))
        .map(|candidate| Match::new(candidate.old, candidate.next, false, false))
        .collect()
}
