//! Typed JSON Patch wire conversions.

use super::{Error, JsonPayload, PatchOperation, Value, Why, pointer, refuse};
use crate::api::json_payload::clone_value_iteratively;
use serde_json::{Map, json};

fn required_str(entry: &Map<String, Value>, name: &str, index: usize) -> Result<String, Error> {
    entry
        .get(name)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| {
            refuse(
                &format!("/{index}/{name}"),
                Why::InvalidOperation,
                "not a pointer",
            )
        })
}

pub(super) fn parse_operation(operation: &Value, index: usize) -> Result<PatchOperation, Error> {
    let entry = operation.as_object().ok_or_else(|| {
        refuse(
            &format!("/{index}"),
            Why::InvalidOperation,
            "not an operation",
        )
    })?;
    let path = required_str(entry, "path", index)?;
    let payload = || {
        entry
            .get("value")
            .map(|value| JsonPayload::from_value(clone_value_iteratively(value)))
            .ok_or_else(|| refuse(&format!("/{index}/value"), Why::InvalidOperation, "missing"))
    };
    match entry.get("op").and_then(Value::as_str) {
        Some("add") => Ok(PatchOperation::Add {
            path,
            value: payload()?,
        }),
        Some("remove") => Ok(PatchOperation::Remove { path }),
        Some("replace") => Ok(PatchOperation::Replace {
            path,
            value: payload()?,
        }),
        Some("move") => Ok(PatchOperation::Move {
            from: required_str(entry, "from", index)?,
            path,
        }),
        Some("copy") => Ok(PatchOperation::Copy {
            from: required_str(entry, "from", index)?,
            path,
        }),
        Some("test") => Ok(PatchOperation::Test {
            path,
            value: payload()?,
        }),
        _ => Err(refuse(
            &format!("/{index}/op"),
            Why::InvalidOperation,
            "unknown operation",
        )),
    }
}

pub(super) fn operation_value(operation: &PatchOperation) -> Value {
    let mut entry = match operation {
        PatchOperation::Add { path, .. } => json!({"op":"add","path":path}),
        PatchOperation::Remove { path } => json!({"op":"remove","path":path}),
        PatchOperation::Replace { path, .. } => json!({"op":"replace","path":path}),
        PatchOperation::Move { from, path } => json!({"op":"move","from":from,"path":path}),
        PatchOperation::Copy { from, path } => json!({"op":"copy","from":from,"path":path}),
        PatchOperation::Test { path, .. } => json!({"op":"test","path":path}),
    };
    if let PatchOperation::Add { value, .. }
    | PatchOperation::Replace { value, .. }
    | PatchOperation::Test { value, .. } = operation
        && let Value::Object(ref mut fields) = entry
    {
        fields.insert("value".into(), clone_value_iteratively(value.as_value()));
    }
    entry
}

pub(super) fn check_operation_shape(operation: &Value, index: usize) -> Result<(), Error> {
    let at = format!("/{index}");
    let Some(entry) = operation.as_object() else {
        return Err(refuse(&at, Why::InvalidOperation, "not an operation"));
    };
    pointer(entry.get("path"), &format!("{at}/path"))?;
    match entry.get("op").and_then(Value::as_str) {
        Some("add" | "replace" | "test") if !entry.contains_key("value") => Err(refuse(
            &format!("{at}/value"),
            Why::InvalidOperation,
            "missing",
        )),
        Some("move" | "copy") => {
            pointer(entry.get("from"), &format!("{at}/from"))?;
            Ok(())
        }
        Some("add" | "remove" | "replace" | "test") => Ok(()),
        _ => Err(refuse(
            &format!("{at}/op"),
            Why::InvalidOperation,
            format!(
                "unknown operation {}",
                entry
                    .get("op")
                    .map_or_else(|| "undefined".into(), Value::to_string)
            ),
        )),
    }
}
