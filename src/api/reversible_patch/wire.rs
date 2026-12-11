//! The JSON form of a reversible tree patch, read with the path of the
//! first malformed field (C2-T-072).

use super::{ReversibleTreePatch, Value, Why, refusal};
use crate::api::Error;

/// Reads the JSON value of a reversible patch. The version and fingerprint
/// values are checked by [`apply_reversible_tree_patch`](super::apply_reversible_tree_patch).
pub(crate) fn read_reversible_patch(value: &Value) -> Result<ReversibleTreePatch, Error> {
    let map = value
        .as_object()
        .ok_or_else(|| refusal("", Why::InvalidPatch, "the patch is no object"))?;
    let version = map
        .get("version")
        .and_then(Value::as_u64)
        .ok_or_else(|| refusal("/version", Why::InvalidPatch, "the version is no integer"))?;
    let version = u8::try_from(version)
        .map_err(|_| refusal("/version", Why::UnsupportedVersion, "unsupported version"))?;
    let fingerprint = |key: &str| {
        map.get(key)
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| refusal(&format!("/{key}"), Why::InvalidPatch, "no fingerprint"))
    };
    let operations = |key: &str| {
        map.get(key)
            .and_then(Value::as_array)
            .cloned()
            .ok_or_else(|| {
                refusal(
                    &format!("/{key}"),
                    Why::InvalidPatch,
                    "no list of operations",
                )
            })
            .and_then(|list| {
                super::JsonPatch::from_value(Value::Array(list)).map_err(|error| {
                    refusal(
                        &format!("/{key}{}", error.path().unwrap_or("")),
                        Why::InvalidPatch,
                        &error.to_string(),
                    )
                })
            })
    };
    Ok(ReversibleTreePatch {
        version,
        before_fingerprint: fingerprint("beforeFingerprint")?,
        after_fingerprint: fingerprint("afterFingerprint")?,
        forward: operations("forward")?,
        inverse: operations("inverse")?,
    })
}
