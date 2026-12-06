//! Offline undo for typed 2.0 trees (C2-T-070 to C2-T-073).

use super::{Error, PatchOptions, Tree, TreeReadOptions, apply_patch, diff_tree, tree_fingerprint};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Two ordinary JSON Patches bound to exact encoded endpoint trees.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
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
pub enum PatchDirection {
    /// Apply the forward operations.
    Forward,
    /// Apply the inverse operations.
    Inverse,
}

/// One presentation-neutral change to the typed tree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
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
                .all(|byte| byte.is_ascii_hexdigit())
        {
            return Err(refusal(path, "invalid-patch"));
        }
    }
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
        Error::Patch { path, .. } => refusal(&format!("{prefix}{path}"), "replay-refused"),
        other => other,
    })?;
    if tree_fingerprint(&result) != *output {
        return Err(refusal(output_path, "result-fingerprint-mismatch"));
    }
    Ok(result)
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
    if left.get("type") != right.get("type") {
        record(changes, TreeChangeKind::Removed, path, left, None);
        record(changes, TreeChangeKind::Added, path, right, None);
        return;
    }
    match (left, right) {
        (Value::Array(a), Value::Array(b)) => compare_array(a, b, path, changes),
        (Value::Object(a), Value::Object(b)) => {
            for (key, value) in b {
                if key == "pos" || key == "srcByteLength" {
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
                if key != "pos" && key != "srcByteLength" && !b.contains_key(key) {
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

fn compare_array(left: &[Value], right: &[Value], path: &str, changes: &mut Vec<TreeChange>) {
    let mut matched = vec![None; right.len()];
    let mut used = vec![false; left.len()];
    match_exact(left, right, &mut matched, &mut used);
    match_by_type(left, right, &mut matched, &mut used);
    let reorder = left.len() == right.len() && used.iter().all(|used| *used);
    for (j, value) in right.iter().enumerate() {
        let at = format!("{path}/{j}");
        match matched[j] {
            Some(i) if reorder && i != j && has_identity(value) => {
                changes.push(TreeChange {
                    kind: TreeChangeKind::Moved,
                    path: at.clone(),
                    node_type: value.get("type").and_then(Value::as_str).map(str::to_owned),
                    before_path: Some(format!("{path}/{i}")),
                    after_path: Some(at),
                    field: None,
                });
            }
            Some(i) if reorder && i != j => {
                record(
                    changes,
                    TreeChangeKind::Removed,
                    &format!("{path}/{i}"),
                    &left[i],
                    None,
                );
                record(changes, TreeChangeKind::Added, &at, value, None);
            }
            Some(i) => compare(&left[i], value, &at, changes),
            None => record(changes, TreeChangeKind::Added, &at, value, None),
        }
    }
    for (i, value) in left.iter().enumerate() {
        if !used[i] {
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

fn match_exact(left: &[Value], right: &[Value], matched: &mut [Option<usize>], used: &mut [bool]) {
    use std::collections::{HashMap, VecDeque};
    let mut by_value: HashMap<String, VecDeque<usize>> = HashMap::new();
    for (index, value) in left.iter().enumerate() {
        by_value
            .entry(without_positions(value).to_string())
            .or_default()
            .push_back(index);
    }
    for (index, value) in right.iter().enumerate() {
        if let Some(old) = by_value
            .get_mut(&without_positions(value).to_string())
            .and_then(VecDeque::pop_front)
        {
            matched[index] = Some(old);
            used[old] = true;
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
        if !used[index] {
            by_type
                .entry(value.get("type").and_then(Value::as_str))
                .or_default()
                .push_back(index);
        }
    }
    for (index, value) in right.iter().enumerate() {
        if matched[index].is_some() {
            continue;
        }
        if let Some(old) = by_type
            .get_mut(&value.get("type").and_then(Value::as_str))
            .and_then(VecDeque::pop_front)
        {
            matched[index] = Some(old);
            used[old] = true;
        }
    }
}

fn has_identity(value: &Value) -> bool {
    value
        .pointer("/carve/identity/id")
        .and_then(Value::as_str)
        .is_some()
}

fn without_positions(value: &Value) -> Value {
    match value {
        Value::Array(items) => Value::Array(items.iter().map(without_positions).collect()),
        Value::Object(map) => Value::Object(
            map.iter()
                .filter(|(key, _)| key.as_str() != "pos" && key.as_str() != "srcByteLength")
                .map(|(key, value)| (key.clone(), without_positions(value)))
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
