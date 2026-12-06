//! Offline undo for typed 2.0 trees (C2-T-070 to C2-T-073).

use super::Value;
use super::{Error, PatchOptions, Tree, TreeReadOptions, apply_patch, diff_tree, tree_fingerprint};
use serde::{Deserialize, Serialize};

/// Two ordinary JSON Patches bound to exact encoded endpoint trees.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct ReversibleTreePatch {
    /// Contract version.
    pub version: u8,
    /// Before to after.
    pub forward: Vec<Value>,
    /// After to before.
    pub inverse: Vec<Value>,
    /// SHA-256 of the before tree.
    pub before_fingerprint: String,
    /// SHA-256 of the after tree.
    pub after_fingerprint: String,
}

/// The endpoint from which replay starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum PatchDirection {
    /// Apply the forward operations.
    Forward,
    /// Apply the inverse operations.
    Inverse,
}

/// One presentation-neutral change to the typed tree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct TreeChange {
    /// Added, removed, moved, or changed.
    pub kind: TreeChangeKind,
    /// RFC 6901 pointer into the encoded tree.
    pub path: String,
    /// The node kind when a node was added or removed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub node_type: Option<String>,
    /// The prior pointer for a moved node.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub before_path: Option<String>,
    /// The later pointer for a moved node.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after_path: Option<String>,
    /// The schema field of a changed node.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
}

/// Structural change kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum TreeChangeKind {
    /// A node was added.
    Added,
    /// A node was removed.
    Removed,
    /// A node moved between sibling slots.
    Moved,
    /// A schema field changed.
    Changed,
}

fn refusal(path: &str, reason: &str) -> Error {
    Error::ReversiblePatch {
        path: path.into(),
        reason: reason.into(),
    }
}

/// Creates a serialized, endpoint-bound undo patch. Both directions are
/// verified before the patch is returned.
///
/// # Errors
/// Refuses invalid trees or an internal patch replay invariant failure.
pub fn create_reversible_tree_patch(
    before: &Tree,
    after: &Tree,
    read: TreeReadOptions<'_>,
) -> Result<ReversibleTreePatch, Error> {
    let patch = ReversibleTreePatch {
        version: 2,
        forward: diff_tree(before, after),
        inverse: diff_tree(after, before),
        before_fingerprint: tree_fingerprint(before),
        after_fingerprint: tree_fingerprint(after),
    };
    for (tree, direction, expected) in [
        (before, PatchDirection::Forward, after),
        (after, PatchDirection::Inverse, before),
    ] {
        let actual = apply_reversible_tree_patch(tree, &patch, direction, read)?;
        if super::encode_tree(&actual) != super::encode_tree(expected) {
            return Err(refusal("", "patch-invariant"));
        }
    }
    Ok(patch)
}

/// Replays one direction atomically, checking both fingerprints.
///
/// # Errors
/// Refuses malformed patches, stale inputs, invalid replay, or a wrong result.
pub fn apply_reversible_tree_patch(
    tree: &Tree,
    patch: &ReversibleTreePatch,
    direction: PatchDirection,
    read: TreeReadOptions<'_>,
) -> Result<Tree, Error> {
    validate_patch_header(patch)?;
    let (operations, input, output, prefix, output_path) = match direction {
        PatchDirection::Forward => (
            &patch.forward,
            &patch.before_fingerprint,
            &patch.after_fingerprint,
            "/forward",
            "/afterFingerprint",
        ),
        PatchDirection::Inverse => (
            &patch.inverse,
            &patch.after_fingerprint,
            &patch.before_fingerprint,
            "/inverse",
            "/beforeFingerprint",
        ),
    };
    if tree_fingerprint(tree) != *input {
        return Err(refusal("", "stale-input"));
    }
    let result = apply_patch(
        tree,
        operations,
        PatchOptions {
            fingerprint: Some(input),
            read,
        },
    )
    .map_err(|error| match error {
        Error::Patch { path, reason } => {
            let at = if reason.starts_with("the result is no tree:") {
                format!("/result{path}")
            } else {
                format!("{prefix}{path}")
            };
            refusal(&at, "replay-refused")
        }
        other => other,
    })?;
    if tree_fingerprint(&result) != *output {
        return Err(refusal(output_path, "result-fingerprint-mismatch"));
    }
    Ok(result)
}

fn validate_patch_header(patch: &ReversibleTreePatch) -> Result<(), Error> {
    if patch.version != 2 {
        return Err(refusal("/version", "unsupported-version"));
    }
    for (path, fingerprint) in [
        ("/beforeFingerprint", &patch.before_fingerprint),
        ("/afterFingerprint", &patch.after_fingerprint),
    ] {
        if fingerprint.len() != 71
            || !fingerprint.starts_with("sha256:")
            || !fingerprint[7..]
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        {
            return Err(refusal(path, "invalid-patch"));
        }
    }
    Ok(())
}

/// Describes content and identity changes, omitting source-position-only edits.
/// The result is independent of the operation grouping of `diff_tree`.
///
/// # Errors
/// Refuses trees that cannot be encoded as 2.0 wire values.
pub fn summarize_tree_changes(before: &Tree, after: &Tree) -> Result<Vec<TreeChange>, Error> {
    let left: Value =
        super::deep_json(&super::encode_tree(before)).map_err(|_| refusal("", "invalid-tree"))?;
    let right: Value =
        super::deep_json(&super::encode_tree(after)).map_err(|_| refusal("", "invalid-tree"))?;
    let mut changes = Vec::new();
    compare(&left, &right, "", &mut changes);
    Ok(changes)
}

fn compare(left: &Value, right: &Value, path: &str, changes: &mut Vec<TreeChange>) {
    if left == right {
        return;
    }
    if is_ast_node_path(path) && left.get("type") != right.get("type") {
        record(changes, TreeChangeKind::Removed, path, left, None);
        record(changes, TreeChangeKind::Added, path, right, None);
        return;
    }
    match (left, right) {
        (Value::Array(a), Value::Array(b)) if is_node_array(a, b, path) => {
            compare_array(a, b, path, changes);
        }
        (Value::Object(a), Value::Object(b)) => {
            for (key, value) in b {
                if is_position_field(path, key) {
                    continue;
                }
                let at = format!("{path}/{}", key.replace('~', "~0").replace('/', "~1"));
                if let Some(old) = a.get(key) {
                    compare(old, value, &at, changes);
                } else {
                    record(changes, TreeChangeKind::Changed, path, value, Some(key));
                }
            }
            for (key, value) in a {
                if !is_position_field(path, key) && !b.contains_key(key) {
                    record(changes, TreeChangeKind::Changed, path, value, Some(key));
                }
            }
        }
        _ => {
            let (node_path, field) = path.rsplit_once('/').unwrap_or((path, ""));
            record(
                changes,
                TreeChangeKind::Changed,
                node_path,
                right,
                Some(field),
            );
        }
    }
}

fn is_node_array(left: &[Value], right: &[Value], path: &str) -> bool {
    is_ast_node_path(path)
        && left
            .iter()
            .chain(right)
            .all(|node| node.get("type").and_then(Value::as_str).is_some())
}

fn compare_array(left: &[Value], right: &[Value], path: &str, changes: &mut Vec<TreeChange>) {
    let mut matched = vec![None; right.len()];
    let mut used = vec![false; left.len()];
    match_exact(left, right, &mut matched, &mut used);
    match_by_identity(left, right, &mut matched, &mut used);
    match_by_type(left, right, &mut matched, &mut used);
    let reordered = reordered_unidentified(left, right, &matched);
    let identified_moves = moved_identified(left, right, &matched);
    for (j, (value, match_index)) in right.iter().zip(&matched).enumerate() {
        let at = format!("{path}/{j}");
        match *match_index {
            Some(i) if identified_moves.get(j) == Some(&true) => {
                changes.push(TreeChange {
                    kind: TreeChangeKind::Moved,
                    path: at.clone(),
                    node_type: value.get("type").and_then(Value::as_str).map(str::to_owned),
                    before_path: Some(format!("{path}/{i}")),
                    after_path: Some(at.clone()),
                    field: None,
                });
                if let Some(old) = left.get(i) {
                    compare(old, value, &at, changes);
                }
            }
            Some(i) if reordered.get(j) == Some(&true) => {
                record(
                    changes,
                    TreeChangeKind::Removed,
                    &format!("{path}/{i}"),
                    left.get(i).unwrap_or(value),
                    None,
                );
                record(changes, TreeChangeKind::Added, &at, value, None);
            }
            Some(i) => {
                if let Some(old) = left.get(i) {
                    compare(old, value, &at, changes);
                }
            }
            None => record(changes, TreeChangeKind::Added, &at, value, None),
        }
    }
    for (i, value) in left.iter().enumerate() {
        if used.get(i) == Some(&false) {
            record(
                changes,
                TreeChangeKind::Removed,
                &format!("{path}/{i}"),
                value,
                None,
            );
        }
    }
}

fn reordered_unidentified(left: &[Value], right: &[Value], matched: &[Option<usize>]) -> Vec<bool> {
    let exact: Vec<Option<usize>> = right
        .iter()
        .zip(matched)
        .map(|(after, prior)| {
            prior.and_then(|old| {
                left.get(old)
                    .filter(|before| {
                        identity(after).is_none()
                            && without_positions(before, "") == without_positions(after, "")
                    })
                    .map(|_| old)
            })
        })
        .collect();
    let mut before_max = vec![None; exact.len()];
    let mut maximum = None;
    for (index, old) in exact.iter().enumerate() {
        if let Some(slot) = before_max.get_mut(index) {
            *slot = maximum;
        }
        maximum = maximum.max(*old);
    }
    let mut after_min = vec![None; exact.len()];
    let mut minimum = None;
    for (index, old) in exact.iter().enumerate().rev() {
        if let Some(slot) = after_min.get_mut(index) {
            *slot = minimum;
        }
        if let Some(old) = old {
            minimum = Some(minimum.map_or(*old, |prior: usize| prior.min(*old)));
        }
    }
    exact
        .iter()
        .enumerate()
        .map(|(index, old)| {
            old.is_some_and(|old| {
                before_max
                    .get(index)
                    .copied()
                    .flatten()
                    .is_some_and(|prior| prior > old)
                    || after_min
                        .get(index)
                        .copied()
                        .flatten()
                        .is_some_and(|later| later < old)
            })
        })
        .collect()
}

fn moved_identified(left: &[Value], right: &[Value], matched: &[Option<usize>]) -> Vec<bool> {
    let mut moved = vec![false; right.len()];
    let mut greatest_prior = None;
    for (j, (value, prior)) in right.iter().zip(matched).enumerate() {
        let Some(i) = prior else {
            continue;
        };
        let same_identity = same_identity(left.get(*i), value);
        if let Some((prior_index, prior_j)) = greatest_prior
            && *i < prior_index
        {
            if same_identity && let Some(slot) = moved.get_mut(j) {
                *slot = true;
            }
            if same_identity_of_match(left, right, matched, prior_j)
                && let Some(slot) = moved.get_mut(prior_j)
            {
                *slot = true;
            }
        }
        if greatest_prior.is_none_or(|(prior_index, _)| *i > prior_index) {
            greatest_prior = Some((*i, j));
        }
    }
    moved
}

fn same_identity_of_match(
    left: &[Value],
    right: &[Value],
    matched: &[Option<usize>],
    j: usize,
) -> bool {
    matched
        .get(j)
        .and_then(|index| *index)
        .and_then(|i| left.get(i))
        .zip(right.get(j))
        .is_some_and(|(old, new)| same_identity(Some(old), new))
}

fn same_identity(old: Option<&Value>, new: &Value) -> bool {
    old.and_then(identity)
        .zip(identity(new))
        .is_some_and(|(a, b)| a == b)
}

fn match_exact(left: &[Value], right: &[Value], matched: &mut [Option<usize>], used: &mut [bool]) {
    use std::collections::{HashMap, VecDeque};
    let mut by_value: HashMap<String, VecDeque<usize>> = HashMap::new();
    for (index, value) in left.iter().enumerate() {
        by_value
            .entry(without_positions(value, "").to_string())
            .or_default()
            .push_back(index);
    }
    for (index, value) in right.iter().enumerate() {
        if let Some(old) = by_value
            .get_mut(&without_positions(value, "").to_string())
            .and_then(VecDeque::pop_front)
        {
            if let Some(slot) = matched.get_mut(index) {
                *slot = Some(old);
            }
            if let Some(slot) = used.get_mut(old) {
                *slot = true;
            }
        }
    }
}

fn match_by_identity(
    left: &[Value],
    right: &[Value],
    matched: &mut [Option<usize>],
    used: &mut [bool],
) {
    use std::collections::{HashMap, VecDeque};
    let mut by_id: HashMap<&str, VecDeque<usize>> = HashMap::new();
    for (index, value) in left.iter().enumerate() {
        if used.get(index) == Some(&false)
            && let Some(id) = identity(value)
        {
            by_id.entry(id).or_default().push_back(index);
        }
    }
    for (index, value) in right.iter().enumerate() {
        if matched.get(index).is_some_and(Option::is_some) {
            continue;
        }
        if let Some(id) = identity(value)
            && let Some(old) = by_id.get_mut(id).and_then(VecDeque::pop_front)
        {
            if let Some(slot) = matched.get_mut(index) {
                *slot = Some(old);
            }
            if let Some(slot) = used.get_mut(old) {
                *slot = true;
            }
        }
    }
}

fn match_by_type(
    left: &[Value],
    right: &[Value],
    matched: &mut [Option<usize>],
    used: &mut [bool],
) {
    use std::collections::{HashMap, VecDeque};
    let mut by_type: HashMap<Option<&str>, VecDeque<usize>> = HashMap::new();
    for (index, value) in left.iter().enumerate() {
        if used.get(index) == Some(&false) {
            by_type
                .entry(value.get("type").and_then(Value::as_str))
                .or_default()
                .push_back(index);
        }
    }
    for (index, value) in right.iter().enumerate() {
        if matched.get(index).is_some_and(Option::is_some) {
            continue;
        }
        if let Some(old) = by_type
            .get_mut(&value.get("type").and_then(Value::as_str))
            .and_then(VecDeque::pop_front)
        {
            if let Some(slot) = matched.get_mut(index) {
                *slot = Some(old);
            }
            if let Some(slot) = used.get_mut(old) {
                *slot = true;
            }
        }
    }
}

fn identity(value: &Value) -> Option<&str> {
    value
        .pointer("/data/carve.identity/id")
        .and_then(Value::as_str)
}

fn is_position_field(path: &str, key: &str) -> bool {
    (matches!(key, "pos" | "segments") && !path.ends_with("/slots") && is_ast_node_path(path))
        || (key == "srcByteLength" && path.is_empty())
}

fn is_ast_node_path(path: &str) -> bool {
    let mut slot_name = false;
    for part in path.split('/') {
        if slot_name {
            slot_name = false;
        } else if part == "slots" {
            slot_name = true;
        } else if matches!(part, "data" | "attrs") {
            return false;
        }
    }
    true
}

fn without_positions(value: &Value, path: &str) -> Value {
    match value {
        Value::Array(items) => Value::Array(
            items
                .iter()
                .enumerate()
                .map(|(index, item)| without_positions(item, &format!("{path}/{index}")))
                .collect(),
        ),
        Value::Object(map) => Value::Object(
            map.iter()
                .filter(|(key, _)| !is_position_field(path, key))
                .map(|(key, value)| {
                    let at = format!("{path}/{}", key.replace('~', "~0").replace('/', "~1"));
                    (key.clone(), without_positions(value, &at))
                })
                .collect(),
        ),
        _ => value.clone(),
    }
}

fn record(
    changes: &mut Vec<TreeChange>,
    kind: TreeChangeKind,
    path: &str,
    value: &Value,
    field: Option<&str>,
) {
    changes.push(TreeChange {
        kind,
        path: path.into(),
        node_type: value.get("type").and_then(Value::as_str).map(str::to_owned),
        field: field.map(str::to_owned),
        before_path: None,
        after_path: None,
    });
}
