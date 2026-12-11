//! The JSON form of a version 2 source patch, read with the path and reason
//! of the first field that is malformed (C2-T-068, C2-T-080).

use super::{SourceEdit, SourcePatch, Why, patch_error};
use crate::api::Error;
use serde_json::{Map, Value};

const FIELDS: [&str; 5] = [
    "version",
    "sourceFingerprint",
    "sourceBytes",
    "targetTreeFingerprint",
    "edits",
];
const EDIT_FIELDS: [&str; 3] = ["startOffset", "endOffset", "replacement"];

fn escape(key: &str) -> String {
    key.replace('~', "~0").replace('/', "~1")
}

fn object<'v>(value: &'v Value, path: &str, what: &str) -> Result<&'v Map<String, Value>, Error> {
    value
        .as_object()
        .ok_or_else(|| patch_error(path, Why::InvalidPatch, what))
}

fn known_fields(map: &Map<String, Value>, path: &str, known: &[&str]) -> Result<(), Error> {
    match map.keys().find(|key| !known.contains(&key.as_str())) {
        Some(key) => Err(patch_error(
            format!("{path}/{}", escape(key)),
            Why::InvalidPatch,
            "unknown patch field",
        )),
        None => Ok(()),
    }
}

fn count(map: &Map<String, Value>, key: &str) -> Option<usize> {
    map.get(key)
        .and_then(Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())
}

/// Reads the JSON value of a source patch. Version, byte count and
/// fingerprint values are checked against the source by
/// [`apply_source_patch`](super::apply_source_patch); this reader only
/// refuses values that have no typed form.
pub(crate) fn read_source_patch(value: &Value) -> Result<SourcePatch, Error> {
    let map = object(value, "", "the patch is no object")?;
    known_fields(map, "", &FIELDS)?;
    let version = map
        .get("version")
        .and_then(Value::as_u64)
        .and_then(|n| u8::try_from(n).ok())
        .ok_or_else(|| {
            patch_error(
                "/version",
                Why::UnsupportedVersion,
                "unsupported source patch version",
            )
        })?;
    let source_bytes = count(map, "sourceBytes")
        .ok_or_else(|| patch_error("/sourceBytes", Why::InvalidPatch, "invalid byte count"))?;
    let fingerprint = |key: &str| {
        map.get(key)
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| {
                patch_error(
                    format!("/{key}"),
                    Why::InvalidFingerprint,
                    "invalid fingerprint",
                )
            })
    };
    let source_fingerprint = fingerprint("sourceFingerprint")?;
    let target_tree_fingerprint = fingerprint("targetTreeFingerprint")?;
    let edits = map
        .get("edits")
        .and_then(Value::as_array)
        .ok_or_else(|| patch_error("/edits", Why::InvalidPatch, "edits must be a list"))?
        .iter()
        .enumerate()
        .map(|(index, edit)| read_edit(edit, &format!("/edits/{index}")))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(SourcePatch {
        version,
        source_fingerprint,
        source_bytes,
        target_tree_fingerprint,
        edits,
    })
}

fn read_edit(value: &Value, path: &str) -> Result<SourceEdit, Error> {
    let map = object(value, path, "edit must be an object")?;
    known_fields(map, path, &EDIT_FIELDS)?;
    let start_offset = count(map, "startOffset").ok_or_else(|| {
        patch_error(
            format!("{path}/startOffset"),
            Why::OutOfBounds,
            "invalid start",
        )
    })?;
    let end_offset = count(map, "endOffset")
        .ok_or_else(|| patch_error(format!("{path}/endOffset"), Why::OutOfBounds, "invalid end"))?;
    let replacement = map
        .get("replacement")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| {
            patch_error(
                format!("{path}/replacement"),
                Why::InvalidPatch,
                "invalid UTF-8 replacement",
            )
        })?;
    Ok(SourceEdit {
        start_offset,
        end_offset,
        replacement,
    })
}
