//! Git keeps the original siblings of each folded sequence. Index by allocation,
//! not by path, since matching can move the enclosing block. Both immutable
//! documents outlive the index and no pointer is dereferenced.
use super::{
    MergeConflict, MergeConflictReason, Merger, SequencePlan, Value, matcher::SiblingLists,
};
use crate::{ast::NodeKind, view::JsonTree};
use std::collections::HashMap;

pub(super) struct Anchors<'a, T> {
    originals: HashMap<usize, &'a [T]>,
    children: HashMap<usize, &'a T>,
    decisions: HashMap<[usize; 3], Decision<T>>,
    trees: [&'a T; 3],
    written: &'a [T; 3],
    /// The containers of all trees by address, read once a retry copies one that `children` does not hold.
    containers: Option<HashMap<usize, &'a T>>,
}

enum Decision<T> {
    Merged(Vec<T>),
    Conflicted(Vec<MergeConflict>),
}

impl<T: Clone> Decision<T> {
    fn record(items: &[T], conflicts: &[MergeConflict], path: &str) -> Self {
        if conflicts.is_empty() {
            return Self::Merged(items.to_vec());
        }
        let mut relative = conflicts.to_vec();
        for conflict in &mut relative {
            if let Some(suffix) = conflict.path.strip_prefix(path) {
                conflict.path = suffix.to_owned();
            }
        }
        Self::Conflicted(relative)
    }

    fn replay(&self, conflicts: &mut Vec<MergeConflict>, path: &str) -> Vec<T> {
        match self {
            Self::Merged(items) => items.clone(),
            Self::Conflicted(relative) => {
                conflicts.extend(relative.iter().cloned().map(|mut conflict| {
                    conflict.path.insert_str(0, path);
                    conflict
                }));
                Vec::new()
            }
        }
    }
}

fn key<T>(items: &[T]) -> usize {
    items.as_ptr().addr()
}

pub(super) fn kind<T: JsonTree>(node: &T) -> NodeKind {
    NodeKind::from_name(node.field("type").and_then(T::string).unwrap_or_default())
}

fn container<T: JsonTree>(node: &T) -> bool {
    !matches!(kind(node), NodeKind::Text | NodeKind::SoftBreak)
}

fn containers<'a, T: JsonTree>(value: &'a T, found: &mut HashMap<usize, &'a T>) {
    if let Some(items) = value.items() {
        for item in items {
            if container(item) {
                found.insert(std::ptr::from_ref(item).addr(), item);
            }
            containers(item, found);
        }
    } else if let Some(fields) = value.entries() {
        for (_, field) in fields {
            containers(field, found);
        }
    }
}

impl<'a, T: JsonTree> Anchors<'a, T> {
    pub(super) fn new(trees: [&'a T; 3], originals: &'a [T; 3]) -> Self {
        let mut index = Self {
            originals: HashMap::new(),
            children: HashMap::new(),
            decisions: HashMap::new(),
            trees,
            written: originals,
            containers: None,
        };
        for (tree, original) in trees.into_iter().zip(originals) {
            index.visit(tree, original);
        }
        index
    }

    fn visit(&mut self, tree: &'a T, original: &'a T) {
        if let Some(fields) = tree.entries() {
            for (field, child) in fields {
                if let Some(other) = original.field(field) {
                    self.visit(child, other);
                }
            }
        } else if let (Some(a), Some(b)) = (tree.items(), original.items()) {
            let wrapped = a.len() != b.len() && b.iter().any(|n| kind(n) == NodeKind::SoftBreak);
            if wrapped {
                self.originals.insert(key(a), b);
            }
            // Folding consumes only text and soft breaks.
            for (left, right) in a
                .iter()
                .filter(|&node| container(node))
                .zip(b.iter().filter(|&node| container(node)))
            {
                if wrapped {
                    self.children.insert(std::ptr::from_ref(right).addr(), left);
                }
                self.visit(left, right);
            }
        }
    }

    // A retry unfolds only its own level. Restore each child's folded
    // subtree before equality checks or recursion into its own sequences.
    pub(super) fn child(&self, node: &'a T) -> &'a T {
        self.children
            .get(&std::ptr::from_ref(node).addr())
            .copied()
            .unwrap_or(node)
    }

    // Alignment changes only plain runs. Rebind the temporary copies of
    // containers to their original folded children, or else to what they were
    // copied from, for the duration of a retry: `decisions` then never holds
    // the address of a copy, and later retries find what is decided.
    fn bind(&mut self, source: &[T], aligned: Option<&[T]>, bound: &mut Vec<usize>) {
        let Some(items) = aligned else { return };
        let containers = |node: &&T| container(*node);
        for (original, copy) in source
            .iter()
            .filter(containers)
            .zip(items.iter().filter(containers))
        {
            let source = std::ptr::from_ref(original).addr();
            let folded = self.children.get(&source).copied();
            if let Some(child) = folded.or_else(|| self.container_at(source)) {
                let address = std::ptr::from_ref(copy).addr();
                self.children.insert(address, child);
                bound.push(address);
            }
        }
    }

    fn container_at(&mut self, address: usize) -> Option<&'a T> {
        let (trees, written) = (self.trees, self.written);
        let known = self.containers.get_or_insert_with(|| {
            let mut found = HashMap::new();
            for tree in trees.into_iter().chain(written) {
                containers(tree, &mut found);
            }
            found
        });
        known.get(&address).copied()
    }

    pub(super) fn wrapped(&self, list: &[T]) -> bool {
        self.originals.contains_key(&key(list))
    }

    fn original(&self, lists: [&'a [T]; 3]) -> Option<[&'a [T]; 3]> {
        let [base, ours, theirs] = lists;
        let lookup = |list| self.originals.get(&key(list)).copied();
        Some([
            lookup(base)?,
            lookup(ours).unwrap_or(ours),
            lookup(theirs).unwrap_or(theirs),
        ])
    }
}

impl Merger<'_> {
    pub(super) fn sequence(&mut self, lists: SiblingLists<'_>, path: &str) -> Value {
        let Some(index) = &self.anchors else {
            return self.array(lists, path);
        };
        let Some(original) = index.original(lists) else {
            return self.array(lists, path);
        };
        let id = lists.map(key);
        if let Some(prior) = index.decisions.get(&id) {
            return Value::Array(prior.replay(&mut self.conflicts, path));
        }
        let start = self.conflicts.len();
        let folded = self.array(lists, path);
        let result = if self.conflicts.len() == start {
            folded
        } else {
            self.retry(original, path, start).unwrap_or(folded)
        };
        if let (Some(index), Value::Array(items)) = (&mut self.anchors, &result) {
            let conflicts = self.conflicts.get(start..).unwrap_or_default();
            index
                .decisions
                .insert(id, Decision::record(items, conflicts, path));
        }
        result
    }

    fn retry(
        &mut self,
        [base, ours, theirs]: SiblingLists<'_>,
        path: &str,
        start: usize,
    ) -> Option<Value> {
        if !ours
            .iter()
            .chain(theirs)
            .any(|node| matches!(kind(node), NodeKind::SoftBreak | NodeKind::HardBreak))
        {
            return None;
        }
        let prior = self.conflicts.len();
        let runs = LineRuns::new(base);
        let left = bridge(base, ours).or_else(|| runs.align(ours));
        let right = bridge(base, theirs).or_else(|| runs.align(theirs));
        let mut bound = Vec::new();
        let index = self.anchors.as_mut()?;
        index.bind(ours, left.as_deref(), &mut bound);
        index.bind(theirs, right.as_deref(), &mut bound);
        let result = self.array(
            [
                base,
                left.as_deref().unwrap_or(ours),
                right.as_deref().unwrap_or(theirs),
            ],
            path,
        );
        let index = self.anchors.as_mut()?;
        for address in bound {
            index.children.remove(&address);
        }
        if self.conflicts.len() != prior {
            // Keep the driver's precise line diagnostic when unfolding a
            // scalar conflict exposes a deletion against an edited line.
            if self.conflicts.get(start).is_some_and(|c| {
                c.reason == super::MergeConflictReason::BothChanged && c.path.ends_with("/value")
            }) && self
                .conflicts
                .get(prior)
                .is_some_and(|c| c.reason == super::MergeConflictReason::DeleteEdit)
            {
                self.conflicts.drain(start..prior);
            } else {
                self.conflicts.truncate(prior);
            }
            return None;
        }
        self.conflicts.truncate(start);
        Some(result)
    }
}

// Removing the breaks without adding spaces preserves each text anchor.
fn bridge<T: JsonTree + Clone>(base: &[T], side: &[T]) -> Option<Vec<T>> {
    let [joined] = side else { return None };
    let text = super::plain_inline(base)?;
    if !text.contains('\n')
        || super::plain_inline(side)? != text.replace('\n', "")
        || kind(joined) != NodeKind::Text
    {
        return None;
    }
    Some(
        base.iter()
            .filter(|&n| kind(n) == NodeKind::Text)
            .cloned()
            .collect(),
    )
}

// A plain run ends at markup or at a break without text on both sides.
fn word<T: JsonTree>(item: &T) -> Option<&str> {
    if kind(item) != NodeKind::Text || item.entries()?.count() != 2 {
        return None;
    }
    item.field("value")?.string()
}

fn segments<T: JsonTree>(mut items: &[T]) -> impl Iterator<Item = (Option<String>, &[T])> {
    std::iter::from_fn(move || {
        let mut text = word(items.first()?).map(str::to_owned);
        let mut len = 1;
        if let Some(value) = &mut text {
            while let Some(br) = items.get(len)
                && kind(br) == NodeKind::SoftBreak
                && br.entries()?.count() == 1
                && let Some(next) = items.get(len + 1).and_then(word)
            {
                value.push(' ');
                value.push_str(next);
                len += 2;
            }
        }
        let (run, rest) = items.split_at(len);
        items = rest;
        Some((text, run))
    })
}

struct LineRuns<'a, T>(HashMap<String, Option<&'a [T]>>);

impl<'a, T: JsonTree + Clone + PartialEq> LineRuns<'a, T> {
    fn new(base: &'a [T]) -> Self {
        let mut runs = HashMap::new();
        for (text, run) in segments(base) {
            if let Some(key) = text {
                runs.entry(key)
                    .and_modify(|prior| *prior = None)
                    .or_insert(Some(run));
            }
        }
        Self(runs)
    }

    fn align(&self, side: &[T]) -> Option<Vec<T>> {
        let mut output = None;
        let mut offset = 0;
        for (text, run) in segments(side) {
            let aligned = text
                .and_then(|key| self.0.get(&key).copied().flatten())
                .unwrap_or(run);
            if aligned != run && output.is_none() {
                output = Some(side.get(..offset)?.to_vec());
            }
            if let Some(items) = &mut output {
                items.extend_from_slice(aligned);
            }
            offset += run.len();
        }
        output
    }
}

// If one revision only deleted siblings, its exact survivors can anchor
// the same deletion beside edits on the other side. Require a unique kind
// for every edited survivor and preserve all preexisting matches.
pub(super) fn common_deletion<T: JsonTree + PartialEq>(
    base: &[T],
    kept: &[T],
    edited: &[T],
    exact: &super::matcher::Matching,
    other: &mut super::matcher::Matching,
) {
    if other.ambiguous_at.is_empty() || !exact.ambiguous_at.is_empty() {
        return;
    }
    let mut counts = HashMap::new();
    for node in base {
        *counts.entry(kind(node)).or_insert(0_usize) += 1;
    }
    let mut next = 0;
    for (at, (anchor, prior)) in exact.map.iter().zip(&other.map).enumerate() {
        if prior.is_some() && prior != anchor {
            return;
        }
        let Some(index) = anchor else { continue };
        let (Some(node), Some(change)) = (base.get(at), edited.get(*index)) else {
            return;
        };
        if *index != next || kept.get(*index) != Some(node) || kind(node) != kind(change) {
            return;
        }
        if node != change && counts.get(&kind(node)) != Some(&1) {
            return;
        }
        next += 1;
    }
    if next == kept.len() {
        other.map.clone_from(&exact.map);
        other.ambiguous_at.clear();
    }
}

// A folded replacement must account for the complete base run.
fn visible_text<T: JsonTree>(items: &[T]) -> String {
    let mut text = String::new();
    for item in items {
        match kind(item) {
            NodeKind::Text => {
                text.push_str(item.field("value").and_then(T::string).unwrap_or_default());
            }
            NodeKind::SoftBreak => text.push(' '),
            _ => {
                if let Some(children) = item.field("children").and_then(T::items) {
                    text.push_str(&visible_text(children));
                }
            }
        }
    }
    text
}

fn possible_deletion<T: JsonTree>(node: &T, text: &str, wrapped: bool) -> bool {
    (wrapped && kind(node) == NodeKind::SoftBreak)
        || word(node).is_some_and(|s| !s.trim().is_empty() && text.contains(s.trim()))
}

fn covers_run(text: &str, visible: &str, wrapped: bool) -> bool {
    if visible == text {
        return true;
    }
    // A subsequence of the original words may have lost an interior word,
    // even when the longer side wrapped that word in markup.
    let mut words = text.split_whitespace();
    !wrapped
        && !visible
            .split_whitespace()
            .all(|word| words.any(|w| w == word))
}

impl SequencePlan<'_> {
    // A one-sided insertion can occur anywhere in the shared replacement.
    pub(super) fn shared_replacement(&self, at: usize) -> bool {
        if self.ours_map.get(at) != Some(&None) || self.theirs_map.get(at) != Some(&None) {
            return false;
        }
        let (Some(a), Some(b)) = (self.ours_gaps.get(at), self.theirs_gaps.get(at)) else {
            return false;
        };
        let (short, long) = if a.len() <= b.len() { (a, b) } else { (b, a) };
        if short.is_empty() || short == long {
            return !short.is_empty();
        }
        let Some(text) = self.base.get(at).and_then(word) else {
            return false;
        };
        if self.ours_map.get(at + 1) == Some(&None) || self.theirs_map.get(at + 1) == Some(&None) {
            return false;
        }
        if !covers_run(text, &visible_text(short), self.wrapped) {
            return false;
        }
        // A surviving piece of the base may be a deletion on the shorter side.
        let mut matched = 0;
        for node in long {
            if short.get(matched) == Some(node) {
                matched += 1;
            } else if possible_deletion(node, text, self.wrapped) {
                return false;
            }
        }
        matched == short.len()
    }

    // An insertion before deleted siblings replaces them until the next match.
    pub(super) fn overlap(&self) -> Option<(usize, MergeConflictReason)> {
        let mut left = None;
        let mut right = None;
        for (at, (ours, theirs)) in self.ours_map.iter().zip(&self.theirs_map).enumerate() {
            if ours.is_some() {
                left = None;
            } else if self.ours_gaps.get(at).is_some_and(|gap| !gap.is_empty()) {
                left = Some(at);
            }
            if theirs.is_some() {
                right = None;
            } else if self.theirs_gaps.get(at).is_some_and(|gap| !gap.is_empty()) {
                right = Some(at);
            }
            if ours.is_none() && theirs.is_none() && left.is_some() != right.is_some() {
                return Some((at, MergeConflictReason::DeleteEdit));
            }
            if let (Some(a), Some(b)) = (left, right)
                && (a != b || (a == at && !self.shared_replacement(a)))
            {
                return Some((at, MergeConflictReason::BothChanged));
            }
        }
        None
    }
}

#[cfg(test)]
#[path = "anchors_test.rs"]
mod tests;
