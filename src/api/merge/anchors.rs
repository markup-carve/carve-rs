//! Git keeps the original siblings of each folded sequence. Index by allocation,
//! not by path, since matching can move the enclosing block. Both immutable
//! documents outlive the index and no pointer is dereferenced.
use super::{MergeConflict, Merger, SequencePlan, Value, matcher::SiblingLists};
use crate::ast::NodeKind;
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Anchors<'a> {
    originals: HashMap<usize, &'a [Value]>,
    children: HashMap<usize, &'a Value>,
    decisions: HashMap<[usize; 3], Decision<Value>>,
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

fn kind(node: &Value) -> NodeKind {
    NodeKind::from_name(node.get("type").and_then(Value::as_str).unwrap_or_default())
}

fn container(node: &Value) -> bool {
    !matches!(kind(node), NodeKind::Text | NodeKind::SoftBreak)
}

impl<'a> Anchors<'a> {
    pub(super) fn new(trees: [&'a Value; 3], originals: &'a [Value; 3]) -> Self {
        let mut index = Self::default();
        for (tree, original) in trees.into_iter().zip(originals) {
            index.visit(tree, original);
        }
        index
    }

    fn visit(&mut self, tree: &'a Value, original: &'a Value) {
        match (tree, original) {
            (Value::Object(a), Value::Object(b)) => {
                for (field, child) in a {
                    if let Some(other) = b.get(field) {
                        self.visit(child, other);
                    }
                }
            }
            (Value::Array(a), Value::Array(b)) => {
                let wrapped =
                    a.len() != b.len() && b.iter().any(|n| kind(n) == NodeKind::SoftBreak);
                if wrapped {
                    self.originals.insert(key(a), b);
                }
                // Folding consumes only text and soft breaks.
                for (left, right) in a
                    .iter()
                    .filter(|node| container(node))
                    .zip(b.iter().filter(|node| container(node)))
                {
                    if wrapped {
                        self.children.insert(std::ptr::from_ref(right).addr(), left);
                    }
                    self.visit(left, right);
                }
            }
            _ => {}
        }
    }

    // A retry unfolds only its own level. Restore each child's folded
    // subtree before equality checks or recursion into its own sequences.
    pub(super) fn child(&self, node: &'a Value) -> &'a Value {
        self.children
            .get(&std::ptr::from_ref(node).addr())
            .copied()
            .unwrap_or(node)
    }

    fn original(&self, lists: SiblingLists<'a>) -> Option<SiblingLists<'a>> {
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
            let [base, ours, theirs] = lists;
            return self.array(base, ours, theirs, path);
        };
        let [base, ours, theirs] = lists;
        let Some(original) = index.original(lists) else {
            return self.array(base, ours, theirs, path);
        };
        let id = lists.map(key);
        if let Some(prior) = index.decisions.get(&id) {
            return Value::Array(prior.replay(&mut self.conflicts, path));
        }
        let start = self.conflicts.len();
        let folded = self.array(base, ours, theirs, path);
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
        let prior = self.conflicts.len();
        let left = bridge(base, ours);
        let right = bridge(base, theirs);
        let result = self.array(
            base,
            left.as_deref().unwrap_or(ours),
            right.as_deref().unwrap_or(theirs),
            path,
        );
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
fn bridge(base: &[Value], side: &[Value]) -> Option<Vec<Value>> {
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
            .filter(|n| kind(n) == NodeKind::Text)
            .cloned()
            .collect(),
    )
}

impl SequencePlan<'_> {
    // An insertion before deleted siblings replaces them until the next match.
    pub(super) fn overlap(&self) -> Option<usize> {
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
            if let (Some(a), Some(b)) = (left, right)
                && (a != b || (a == at && self.ours_gaps.get(a) != self.theirs_gaps.get(b)))
            {
                return Some(at);
            }
        }
        None
    }
}
