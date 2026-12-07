//! Semantic tree changes, independent of JSON Patch operation grouping (C2-T-073).
//!
//! The records match carve-js `summarizeTreeChanges` record for record.

use super::{TreeChange, TreeChangeKind};
use crate::api::Value;
use serde_json::Map;
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

mod matching;

use matching::{
    Indexed, Match, counts, edit_pairs, moving_matches, paired_duplicates, single_shift,
};

type Object = Map<String, Value>;

const GEOMETRY: [&str; 3] = ["pos", "segments", "srcByteLength"];
const OPAQUE: [&str; 5] = ["data", "attrs", "props", "payload", "resources"];

struct Located<'v> {
    path: String,
    value: &'v Value,
    key: String,
    kind: &'v str,
}

/// A removed node whose unique key reappears under another parent.
struct CrossMove<'v> {
    removed: usize,
    added: usize,
    old: &'v Located<'v>,
    next: &'v Located<'v>,
}

/// Lookups over the located nodes of both trees and the recorded additions.
struct NodeIndex<'v, 'c> {
    old_by_path: HashMap<&'v str, &'v Located<'v>>,
    new_by_key: HashMap<&'v str, &'v Located<'v>>,
    old_counts: HashMap<&'v str, usize>,
    new_counts: HashMap<&'v str, usize>,
    additions: HashMap<&'c str, usize>,
}

impl<'v, 'c> NodeIndex<'v, 'c> {
    fn new(old: &'v [Located<'v>], new: &'v [Located<'v>], changes: &'c [TreeChange]) -> Self {
        let key_counts = |nodes: &'v [Located<'v>]| counts(nodes.iter().map(|node| &node.key));
        Self {
            old_by_path: old.iter().map(|node| (node.path.as_str(), node)).collect(),
            new_by_key: new.iter().map(|node| (node.key.as_str(), node)).collect(),
            old_counts: key_counts(old),
            new_counts: key_counts(new),
            additions: changes
                .iter()
                .enumerate()
                .filter(|(_, change)| change.kind == TreeChangeKind::Added)
                .map(|(index, change)| (change.path.as_str(), index))
                .collect(),
        }
    }
}

fn pointer(key: &str) -> String {
    key.replace('~', "~0").replace('/', "~1")
}

fn unpointer(segment: &str) -> String {
    segment.replace("~1", "/").replace("~0", "~")
}

fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(head, _)| head)
}

fn is_node_type(name: &str) -> bool {
    crate::ast::owned::Node::tag_index(name).is_some()
}

fn index_of(segment: &str) -> i64 {
    segment.parse().unwrap_or(0)
}

/// Document order in the later tree: numeric for array members, key order for fields.
fn path_order(left: &str, right: &str, later: &Value) -> Ordering {
    let a: Vec<&str> = left.split('/').collect();
    let b: Vec<&str> = right.split('/').collect();
    let mut at = Some(later);
    for (x, y) in a.iter().zip(&b).skip(1) {
        if x == y {
            at = at.and_then(|value| match value {
                Value::Array(items) => usize::try_from(index_of(x))
                    .ok()
                    .and_then(|index| items.get(index)),
                Value::Object(map) => map.get(&unpointer(x)),
                _ => None,
            });
            continue;
        }
        if at.is_some_and(Value::is_array) {
            return index_of(x).cmp(&index_of(y));
        }
        return if unpointer(x) < unpointer(y) {
            Ordering::Less
        } else {
            Ordering::Greater
        };
    }
    a.len().cmp(&b.len())
}

fn can_descend(old: Option<&Value>, next: Option<&Value>, ast: bool) -> bool {
    let (Some(old), Some(next)) = (old, next) else {
        return false;
    };
    if !ast {
        return false;
    }
    if old.is_object() && next.is_object() {
        return true;
    }
    let (Value::Array(old), Value::Array(next)) = (old, next) else {
        return false;
    };
    let mut entries = old.iter().chain(next);
    let nodes = entries
        .clone()
        .any(|value| value.get("type").is_some_and(Value::is_string));
    nodes || (old.len() == next.len() && entries.any(Value::is_object))
}

/// Collects the node-change records of one comparison.
struct Summary {
    changes: Vec<TreeChange>,
    identity: bool,
    /// Later-tree path to the earlier-tree path it was compared with.
    paired: HashMap<String, String>,
}

impl Summary {
    fn node_type(value: &Value, ast: bool) -> Option<&str> {
        if !ast {
            return None;
        }
        value
            .get("type")
            .and_then(Value::as_str)
            .filter(|name| value.is_object() && is_node_type(name))
    }

    /// The value without source geometry on AST nodes; opaque fields stay as written.
    fn semantic(value: &Value, ast: bool) -> Value {
        match value {
            Value::Array(items) => {
                Value::Array(items.iter().map(|item| Self::semantic(item, ast)).collect())
            }
            Value::Object(map) => {
                let node = Self::node_type(value, ast).is_some();
                Value::Object(
                    map.iter()
                        .filter(|(key, _)| !node || !GEOMETRY.contains(&key.as_str()))
                        .map(|(key, child)| {
                            let inner = ast && (!node || !OPAQUE.contains(&key.as_str()));
                            (key.clone(), Self::semantic(child, inner))
                        })
                        .collect(),
                )
            }
            _ => value.clone(),
        }
    }

    fn equal(before: &Value, after: &Value, ast: bool) -> bool {
        before == after || Self::semantic(before, ast) == Self::semantic(after, ast)
    }

    fn host_id<'v>(&self, value: &'v Value) -> Option<&'v str> {
        if !self.identity {
            return None;
        }
        value
            .get("data")
            .filter(|data| data.is_object())
            .and_then(|data| data.get("carve.identity"))
            .filter(|identity| identity.is_object())
            .and_then(|identity| identity.get("id"))
            .and_then(Value::as_str)
    }

    fn key(&self, value: &Value) -> String {
        match self.host_id(value) {
            Some(id) if value.is_object() => format!("id:{id}"),
            _ => format!("shape:{}", Self::semantic(value, true)),
        }
    }

    fn keys(&self, values: &[Value]) -> Vec<String> {
        values.iter().map(|value| self.key(value)).collect()
    }

    fn matches(old_keys: &[String], new_keys: &[String]) -> Vec<Match> {
        if let Some(shifted) = single_shift(old_keys, new_keys) {
            return shifted;
        }
        let old_counts = counts(old_keys.iter());
        let new_counts = counts(new_keys.iter());
        let unique = |key: &str| old_counts.get(key) == Some(&1) && new_counts.get(key) == Some(&1);
        let old_index: HashMap<&str, usize> = old_keys
            .iter()
            .enumerate()
            .map(|(index, key)| (key.as_str(), index))
            .collect();
        let anchors: Vec<Match> = new_keys
            .iter()
            .enumerate()
            .filter(|(_, key)| unique(key))
            .filter_map(|(next, key)| {
                old_index
                    .get(key.as_str())
                    .map(|&old| Match::new(old, next, key.starts_with("id:"), false))
            })
            .collect();
        let duplicates = paired_duplicates(old_keys, new_keys, &anchors);
        let by_next: HashSet<usize> = duplicates.iter().map(|pairing| pairing.next).collect();
        let mut matches = anchors;
        matches.extend(duplicates);
        for (next, key) in new_keys.iter().enumerate() {
            if unique(key) || by_next.contains(&next) {
                continue;
            }
            if old_keys.get(next) == Some(key) {
                matches.push(Match::new(next, next, false, true));
            }
        }
        matches.sort_by_key(|pairing| pairing.next);
        matches
    }

    fn node_change(&mut self, kind: TreeChangeKind, value: &Value, path: String) {
        self.changes.push(TreeChange {
            kind,
            path,
            node_type: Self::node_type(value, true).map(str::to_owned),
            before_path: None,
            after_path: None,
            field: None,
        });
    }

    fn moved(&mut self, value: &Value, from: String, to: String, node_type: Option<&str>) {
        self.changes.push(TreeChange {
            kind: TreeChangeKind::Moved,
            path: to.clone(),
            node_type: node_type
                .or_else(|| Self::node_type(value, true))
                .map(str::to_owned),
            before_path: Some(from),
            after_path: Some(to),
            field: None,
        });
    }

    fn matched_changes(
        &mut self,
        before: &[Value],
        after: &[Value],
        paths: (&str, &str),
        matches: &[Match],
    ) {
        let (path, before_path) = paths;
        let moving = moving_matches(matches);
        for pairing in matches {
            let (to, from) = (
                format!("{path}/{}", pairing.next),
                format!("{before_path}/{}", pairing.old),
            );
            let (Some(old), Some(next)) = (before.get(pairing.old), after.get(pairing.next)) else {
                continue;
            };
            if moving.contains(&pairing.next) {
                self.moved(next, from.clone(), to.clone(), None);
            }
            if pairing.by_id {
                self.compare(old, next, &to, true, &from);
            }
        }
    }

    /// Same-index leftovers that keep their type and are duplicates or emptied containers.
    fn aligned(
        &self,
        old_rest: &[Indexed<'_>],
        new_rest: &[Indexed<'_>],
        duplicates: &HashSet<String>,
    ) -> Vec<Match> {
        old_rest
            .iter()
            .filter_map(|old| {
                let next = new_rest.iter().find(|item| item.index == old.index)?;
                let children = |value: &Value| {
                    value
                        .get("children")
                        .and_then(Value::as_array)
                        .map(Vec::len)
                };
                let emptied = matches!(
                    (children(old.value), children(next.value)),
                    (Some(a), Some(b)) if a == 0 || b == 0
                );
                let keep = old.kind.is_some()
                    && old.kind == next.kind
                    && (duplicates.contains(&self.key(old.value))
                        || duplicates.contains(&self.key(next.value))
                        || emptied);
                keep.then(|| Match::new(old.index, next.index, false, false))
            })
            .collect()
    }

    fn unmatched<'a>(
        &mut self,
        before: &'a [Value],
        after: &'a [Value],
        paths: (&str, &str),
        matches: &[Match],
        duplicates: &HashSet<String>,
    ) {
        let (path, before_path) = paths;
        let old_used: HashSet<usize> = matches.iter().map(|m| m.old).collect();
        let new_used: HashSet<usize> = matches.iter().map(|m| m.next).collect();
        let rest = |values: &'a [Value], used: &HashSet<usize>| -> Vec<Indexed<'a>> {
            values
                .iter()
                .enumerate()
                .filter(|(index, _)| !used.contains(index))
                .map(|(index, value)| Indexed::new(value, index))
                .collect()
        };
        let old_rest = rest(before, &old_used);
        let new_rest = rest(after, &new_used);
        let mut pairs = self.aligned(&old_rest, &new_rest, duplicates);
        let aligned_old: HashSet<usize> = pairs.iter().map(|m| m.old).collect();
        let aligned_new: HashSet<usize> = pairs.iter().map(|m| m.next).collect();
        let eligible_old = self.eligible(&old_rest, &aligned_old, duplicates);
        let eligible_new = self.eligible(&new_rest, &aligned_new, duplicates);
        pairs.extend(edit_pairs(
            &eligible_old,
            &eligible_new,
            !matches.is_empty(),
        ));
        let paired_old: HashSet<usize> = pairs.iter().map(|m| m.old).collect();
        let paired_new: HashSet<usize> = pairs.iter().map(|m| m.next).collect();
        for pairing in &pairs {
            let (to, from) = (
                format!("{path}/{}", pairing.next),
                format!("{before_path}/{}", pairing.old),
            );
            if let (Some(old), Some(next)) = (before.get(pairing.old), after.get(pairing.next)) {
                self.compare(old, next, &to, true, &from);
            }
        }
        for item in old_rest
            .iter()
            .filter(|item| !paired_old.contains(&item.index))
        {
            self.node_change(
                TreeChangeKind::Removed,
                item.value,
                format!("{before_path}/{}", item.index),
            );
        }
        for item in new_rest
            .iter()
            .filter(|item| !paired_new.contains(&item.index))
        {
            self.node_change(
                TreeChangeKind::Added,
                item.value,
                format!("{path}/{}", item.index),
            );
        }
    }

    fn eligible<'i, 'v>(
        &self,
        items: &'i [Indexed<'v>],
        aligned: &HashSet<usize>,
        duplicates: &HashSet<String>,
    ) -> Vec<&'i Indexed<'v>> {
        items
            .iter()
            .filter(|item| {
                !aligned.contains(&item.index) && !duplicates.contains(&self.key(item.value))
            })
            .collect()
    }

    fn node_array(&mut self, before: &[Value], after: &[Value], path: &str, before_path: &str) {
        let old_keys = self.keys(before);
        let new_keys = self.keys(after);
        let matches = Self::matches(&old_keys, &new_keys);
        let duplicates: HashSet<String> = counts(old_keys.iter().chain(&new_keys))
            .into_iter()
            .filter(|&(_, count)| count > 2)
            .map(|(key, _)| key.to_owned())
            .collect();
        self.matched_changes(before, after, (path, before_path), &matches);
        self.unmatched(before, after, (path, before_path), &matches, &duplicates);
    }

    fn field(
        &mut self,
        (before, after): (&Object, &Object),
        key: &str,
        (path, before_path): (&str, &str),
        ast: bool,
    ) {
        let old = before.get(key);
        let next = after.get(key);
        let node_type = Self::node_type_of(after, ast);
        let child_ast = ast && (node_type.is_none() || !OPAQUE.contains(&key));
        if can_descend(old, next, child_ast) {
            if let (Some(old), Some(next)) = (old, next) {
                let segment = pointer(key);
                self.compare(
                    old,
                    next,
                    &format!("{path}/{segment}"),
                    child_ast,
                    &format!("{before_path}/{segment}"),
                );
            }
            return;
        }
        if let (Some(old), Some(next)) = (old, next)
            && Self::equal(old, next, child_ast)
        {
            return;
        }
        self.changes.push(TreeChange {
            kind: TreeChangeKind::Changed,
            path: path.to_owned(),
            node_type: node_type.map(str::to_owned),
            before_path: None,
            after_path: None,
            field: Some(key.to_owned()),
        });
    }

    fn node_type_of(map: &Object, ast: bool) -> Option<&str> {
        if !ast {
            return None;
        }
        map.get("type")
            .and_then(Value::as_str)
            .filter(|name| is_node_type(name))
    }

    fn fields(&mut self, before: &Object, after: &Object, paths: (&str, &str), ast: bool) {
        let node = Self::node_type_of(after, ast).is_some();
        let keys = before
            .keys()
            .chain(after.keys().filter(|key| !before.contains_key(*key)));
        for key in keys {
            if node && (key == "type" || GEOMETRY.contains(&key.as_str())) {
                continue;
            }
            self.field((before, after), key, paths, ast);
        }
    }

    fn compare(&mut self, before: &Value, after: &Value, path: &str, ast: bool, before_path: &str) {
        self.paired.insert(path.to_owned(), before_path.to_owned());
        if Self::equal(before, after, ast) {
            return;
        }
        match (before, after) {
            (Value::Array(old), Value::Array(next)) if ast => {
                if old
                    .iter()
                    .chain(next)
                    .any(|value| Self::node_type(value, true).is_some())
                {
                    self.node_array(old, next, path, before_path);
                } else {
                    for (index, (left, right)) in old.iter().zip(next).enumerate() {
                        self.compare(
                            left,
                            right,
                            &format!("{path}/{index}"),
                            true,
                            &format!("{before_path}/{index}"),
                        );
                    }
                }
            }
            (Value::Object(old), Value::Object(next)) => {
                if let (Some(a), Some(b)) =
                    (Self::node_type(before, ast), Self::node_type(after, ast))
                    && a != b
                {
                    self.node_change(TreeChangeKind::Removed, before, before_path.to_owned());
                    self.node_change(TreeChangeKind::Added, after, path.to_owned());
                    return;
                }
                self.fields(old, next, (path, before_path), ast);
            }
            _ => {}
        }
    }

    fn locate<'v>(&self, value: &'v Value, path: &str, found: &mut Vec<Located<'v>>) {
        match value {
            Value::Array(items) => {
                for (index, child) in items.iter().enumerate() {
                    self.locate(child, &format!("{path}/{index}"), found);
                }
            }
            Value::Object(map) => {
                let kind = Self::node_type(value, true);
                if let Some(kind) = kind {
                    found.push(Located {
                        path: path.to_owned(),
                        value,
                        key: self.key(value),
                        kind,
                    });
                }
                for (field, child) in map {
                    if kind.is_some() && OPAQUE.contains(&field.as_str()) {
                        continue;
                    }
                    self.locate(child, &format!("{path}/{}", pointer(field)), found);
                }
            }
            _ => {}
        }
    }

    /// A removal whose node key is unique in both trees, keeps its type, and
    /// lands under a parent that was not paired with its old parent.
    fn cross_parent_pair<'v>(
        &self,
        removed: usize,
        nodes: &NodeIndex<'v, '_>,
    ) -> Option<CrossMove<'v>> {
        let change = self.changes.get(removed)?;
        if change.kind != TreeChangeKind::Removed {
            return None;
        }
        let old = *nodes.old_by_path.get(change.path.as_str())?;
        let key = old.key.as_str();
        if nodes.old_counts.get(key) != Some(&1) || nodes.new_counts.get(key) != Some(&1) {
            return None;
        }
        let next = *nodes.new_by_key.get(key)?;
        if next.kind != old.kind {
            return None;
        }
        // Reordered parents can share a path, so compare the pairing, not the paths.
        if self.paired.get(parent(&next.path)).map(String::as_str) == Some(parent(&old.path)) {
            return None;
        }
        let added = *nodes.additions.get(next.path.as_str())?;
        Some(CrossMove {
            removed,
            added,
            old,
            next,
        })
    }

    fn reconcile_cross_parent_moves(&mut self, before: &Value, after: &Value) {
        let has = |kind| self.changes.iter().any(|change| change.kind == kind);
        if !has(TreeChangeKind::Removed) || !has(TreeChangeKind::Added) {
            return;
        }
        let mut old_nodes = Vec::new();
        let mut new_nodes = Vec::new();
        self.locate(before, "", &mut old_nodes);
        self.locate(after, "", &mut new_nodes);
        let nodes = NodeIndex::new(&old_nodes, &new_nodes, &self.changes);
        let moves: Vec<CrossMove<'_>> = (0..self.changes.len())
            .filter_map(|index| self.cross_parent_pair(index, &nodes))
            .collect();
        if moves.is_empty() {
            return;
        }
        let dropped: HashSet<usize> = moves.iter().flat_map(|m| [m.removed, m.added]).collect();
        let mut index = 0;
        self.changes.retain(|_| {
            index += 1;
            !dropped.contains(&(index - 1))
        });
        for CrossMove { old, next, .. } in moves {
            self.moved(
                next.value,
                old.path.clone(),
                next.path.clone(),
                Some(next.kind),
            );
            if self.host_id(old.value).is_some() {
                self.compare(old.value, next.value, &next.path, true, &old.path);
            }
        }
    }
}

/// The C2-T-073 change records between two encoded trees, in later-tree document order.
pub(super) fn semantic_tree_changes(
    before: &Value,
    after: &Value,
    identity: bool,
) -> Vec<TreeChange> {
    let mut summary = Summary {
        changes: Vec::new(),
        identity,
        paired: HashMap::new(),
    };
    summary.compare(before, after, "", true, "");
    summary.reconcile_cross_parent_moves(before, after);
    let mut changes = summary.changes;
    changes.sort_by(|a, b| path_order(&a.path, &b.path, after));
    changes
}
