//! Offline undo for typed 2.0 trees (C2-T-070 to C2-T-073).

use super::Value;
use super::{
    Error, JsonPatch, PatchErrorReason, PatchOptions, ReversiblePatchReason as Why, Tree,
    TreeReadOptions, apply_patch, diff_tree, tree_fingerprint,
};
use serde::{Deserialize, Serialize};

mod summary;
mod wire;
pub(crate) use wire::read_reversible_patch;

/// Two ordinary JSON Patches bound to exact encoded endpoint trees.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct ReversibleTreePatch {
    /// Contract version.
    pub version: u8,
    /// Before to after.
    pub forward: JsonPatch,
    /// After to before.
    pub inverse: JsonPatch,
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
    pub node_type: Option<super::NodeType>,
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

fn refusal(path: &str, reason: Why, message: &str) -> Error {
    Error::reversible_patch(path, reason, message)
}

/// Creates a serialized, endpoint-bound undo patch. Both directions are
/// verified before the patch is returned.
///
/// # Errors
/// Refuses invalid trees or an internal patch replay invariant failure.
pub fn create_reversible_tree_patch(
    before: &Tree,
    after: &Tree,
    read: &TreeReadOptions<'_>,
) -> Result<ReversibleTreePatch, Error> {
    let patch = ReversibleTreePatch {
        version: 2,
        forward: diff_tree(before, after)?,
        inverse: diff_tree(after, before)?,
        before_fingerprint: tree_fingerprint(before),
        after_fingerprint: tree_fingerprint(after),
    };
    for (tree, direction, expected, at) in [
        (before, PatchDirection::Forward, after, "/afterFingerprint"),
        (after, PatchDirection::Inverse, before, "/beforeFingerprint"),
    ] {
        let actual = apply_reversible_tree_patch(tree, &patch, direction, read)?;
        if super::encode_tree(&actual) != super::encode_tree(expected) {
            return Err(refusal(
                at,
                Why::ResultFingerprintMismatch,
                "the replay does not give the endpoint",
            ));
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
    read: &TreeReadOptions<'_>,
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
        return Err(refusal(
            "",
            Why::StaleInput,
            "the tree is not the start endpoint",
        ));
    }
    let result = apply_patch(
        tree,
        operations,
        &PatchOptions {
            fingerprint: Some(input),
            read: *read,
        },
    )
    .map_err(|error| match error {
        Error::Patch {
            path,
            reason,
            message,
            ..
        } => {
            let at = if reason == PatchErrorReason::ResultInvalid {
                format!("/result{path}")
            } else {
                format!("{prefix}{path}")
            };
            refusal(&at, Why::ReplayRefused, &message)
        }
        other => other,
    })?;
    if tree_fingerprint(&result) != *output {
        return Err(refusal(
            output_path,
            Why::ResultFingerprintMismatch,
            "the result is not the stored endpoint",
        ));
    }
    Ok(result)
}

fn validate_patch_header(patch: &ReversibleTreePatch) -> Result<(), Error> {
    if patch.version != 2 {
        return Err(refusal(
            "/version",
            Why::UnsupportedVersion,
            "unsupported version",
        ));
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
            return Err(refusal(path, Why::InvalidPatch, "no sha256 fingerprint"));
        }
    }
    Ok(())
}

/// Describes content and identity changes, omitting source-position-only edits.
/// The result is independent of the operation grouping of `diff_tree`. When
/// `read` carries declarations or annotations, both trees are checked with it
/// first (C2-T-073).
///
/// # Errors
/// [`Error::Tree`] for a tree the reader refuses with `read`, or one that
/// cannot be encoded as a 2.0 wire value.
pub fn summarize_tree_changes(
    before: &Tree,
    after: &Tree,
    read: &TreeReadOptions<'_>,
) -> Result<Vec<TreeChange>, Error> {
    // A `Tree` is read once when it is built; a second full read only adds
    // the checks of supplied declarations or annotations.
    if !read.extensions.is_empty() || read.annotations.is_some() {
        super::validate_tree(before, read)?;
        super::validate_tree(after, read)?;
    }
    let wire = |tree: &Tree| -> Result<Value, Error> {
        super::deep_json(&super::encode_tree(tree)).map_err(|e| {
            crate::reader::TreeError::new(
                "",
                super::TreeErrorReason::InvalidValue,
                format!("the tree has no JSON form: {e}"),
            )
            .into()
        })
    };
    before.on_the_stack_of_both(after, || {
        let (left, right) = (wire(before)?, wire(after)?);
        Ok(summary::semantic_tree_changes(&left, &right, true))
    })
}
