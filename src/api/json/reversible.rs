//! `applyReversibleTreePatch` at the JSON boundary (C2-T-071).

use super::{Carve, Error, Value, json, tree, tree_value};
use crate::api::{self, PatchDirection};

pub(super) fn apply(host: &Carve, req: &Value) -> Result<Value, Error> {
    let wire = req
        .get("patch")
        .ok_or_else(|| Error::option("patch", "a reversible patch is required"))?;
    let patch = api::read_reversible_patch(wire)?;
    let direction = match req.get("direction").and_then(Value::as_str) {
        Some("forward") => PatchDirection::Forward,
        Some("inverse") => PatchDirection::Inverse,
        _ => return Err(Error::option("direction", "expected forward or inverse")),
    };
    let extensions = host.declarations();
    let result = api::apply_reversible_tree_patch(
        &tree(host, req)?,
        &patch,
        direction,
        &api::TreeReadOptions {
            extensions: &extensions,
            ..api::TreeReadOptions::default()
        },
    )?;
    Ok(json!({"tree": tree_value(&result)}))
}
