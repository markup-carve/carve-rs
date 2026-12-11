//! C2-A-203, C2-A-207 and C2-A-214 annotation-range sidecar checks.

use super::{TreeError, TreeErrorReason, check_opaque, extension_names_with, refuse, schema};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

fn data() -> &'static Value {
    static SLOTS: OnceLock<Value> = OnceLock::new();
    SLOTS.get_or_init(|| {
        serde_json::from_str(include_str!("../../spec-data/node-slots.json")).unwrap_or(Value::Null)
    })
}

fn sidecar_schema() -> Result<&'static Value, TreeError> {
    static SCHEMA: OnceLock<Result<Value, String>> = OnceLock::new();
    let parsed = SCHEMA.get_or_init(|| {
        serde_json::from_str(include_str!(
            "../../spec-data/annotation-ranges.schema.json"
        ))
        .map_err(|error: serde_json::Error| error.to_string())
    });
    parsed
        .as_ref()
        .map_err(|reason| TreeError::new("", TreeErrorReason::InvalidAnnotations, reason))
}

pub(crate) fn validate_annotation_shape(value: &Value) -> Result<(), TreeError> {
    schema::validate(value, sidecar_schema()?).map_err(|mut error| {
        error.reason = TreeErrorReason::InvalidAnnotations;
        error
    })
}

fn range_value_schema() -> Result<&'static Value, TreeError> {
    static SCHEMA: OnceLock<Result<Value, String>> = OnceLock::new();
    let parsed = SCHEMA.get_or_init(|| {
        serde_json::from_str(include_str!(
            "../../spec-data/schemas/carve-range.schema.json"
        ))
        .map_err(|error: serde_json::Error| error.to_string())
    });
    parsed
        .as_ref()
        .map_err(|reason| TreeError::new("", TreeErrorReason::InvalidAnnotations, reason))
}

fn node_at<'a>(root: &'a Value, path: &str) -> Option<&'a Value> {
    let node = root.pointer(path)?;
    node.get("type").is_some().then_some(node)
}

fn child_text(value: &Value, root: &Value) -> String {
    match value {
        Value::Array(items) => items.iter().map(|item| child_text(item, root)).collect(),
        Value::Object(map) if map.contains_key("type") => annotation_text(value, root),
        Value::Object(map) => map.values().map(|item| child_text(item, root)).collect(),
        _ => String::new(),
    }
}

fn annotation_text(node: &Value, root: &Value) -> String {
    let ty = node["type"].as_str().unwrap_or("");
    let mut out = match ty {
        "soft_break" | "hard_break" => "\n".to_string(),
        "non_breaking_space" => "\u{a0}".to_string(),
        "smart_punctuation" => node["source"].as_str().unwrap_or("").to_string(),
        _ => node["value"]
            .as_str()
            .or_else(|| node["alt"].as_str())
            .unwrap_or("")
            .to_string(),
    };
    if let Some(slots) = data()
        .get("nodes")
        .and_then(|nodes| nodes.get(ty))
        .and_then(Value::as_array)
    {
        for slot in slots.iter().filter_map(Value::as_str) {
            let mut values = vec![node];
            for part in slot.split('.') {
                if part == "*" {
                    let name = node["name"].as_str().unwrap_or("");
                    let declared = root["extensions"]
                        .as_array()
                        .and_then(|list| list.iter().find(|decl| decl["name"] == name));
                    let keys = declared.and_then(|decl| decl["slots"].as_array());
                    values = values
                        .iter()
                        .flat_map(|value| {
                            keys.into_iter()
                                .flatten()
                                .filter_map(|key| value.get(key.as_str()?))
                        })
                        .collect();
                } else {
                    values = values.iter().filter_map(|value| value.get(part)).collect();
                }
            }
            for value in values {
                out.push_str(&child_text(value, root));
            }
        }
    }
    out
}

fn under(endpoint: &str, node: &str) -> bool {
    endpoint == node
        || endpoint
            .strip_prefix(node)
            .is_some_and(|rest| rest.starts_with('/'))
}

fn qualified(name: &str) -> bool {
    let part = |p: &str| {
        let mut chars = p.chars();
        chars.next().is_some_and(|c| c.is_ascii_alphabetic())
            && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    };
    name.contains('.') && name.split('.').all(part)
}

/// C2-A-214: range data follows the node data rules of C2-A-029 and C2-A-189.
/// A bad key is reported at the range's data, as the spec model does (CC-2481).
fn check_range_data(
    data: &Value,
    path: &str,
    declarations: &HashMap<String, Value>,
) -> Result<(), TreeError> {
    for (key, value) in data.as_object().into_iter().flatten() {
        if !qualified(key) {
            return Err(refuse(path, TreeErrorReason::InvalidAnnotations, "data key is not a qualified name"));
        }
        if !declarations.contains_key(key) {
            return Err(refuse(path, TreeErrorReason::InvalidAnnotations, "undeclared data key"));
        }
        check_opaque(value, &format!("{path}/{key}"))?;
        if key == "carve.range"
            && declarations
                .get(key)
                .and_then(|decl| decl.get("version"))
                .and_then(Value::as_str)
                == Some("1")
            && schema::validate(value, range_value_schema()?).is_err()
        {
            return Err(refuse(
                &format!("{path}/carve.range"),
                TreeErrorReason::InvalidAnnotations, "invalid carve.range version 1 value",
            ));
        }
    }
    Ok(())
}

fn checked_ranges<'a>(
    root: &Value,
    annotations: &'a Value,
    extensions: &[crate::api::extension::ExtensionDeclaration],
) -> Result<HashMap<&'a str, &'a Value>, TreeError> {
    validate_annotation_shape(annotations)?;
    let declarations = extension_names_with(root, extensions)?;
    let mut ranges = HashMap::new();
    for (index, range) in annotations["ranges"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
    {
        let id = range["id"].as_str().unwrap_or("");
        if let Some(data) = range.get("data") {
            check_range_data(data, &format!("/ranges/{index}/data"), &declarations)?;
        }
        if ranges.insert(id, range).is_some() {
            return Err(refuse(
                &format!("/ranges/{index}/id"),
                TreeErrorReason::InvalidAnnotations, "duplicate annotation range id",
            ));
        }
        for side in ["start", "end"] {
            let endpoint = &range[side];
            let path = endpoint["path"].as_str().unwrap_or("");
            let at = format!("/ranges/{index}/{side}");
            let node = node_at(root, path)
                .ok_or_else(|| refuse(&format!("{at}/path"), TreeErrorReason::InvalidAnnotations, "range endpoint names no node"))?;
            let offset = endpoint["offset"].as_u64().unwrap_or(u64::MAX);
            let text = annotation_text(node, root);
            if usize::try_from(offset)
                .map_or(true, |at| at > text.len() || !text.is_char_boundary(at))
            {
                return Err(refuse(
                    &format!("{at}/offset"),
                    TreeErrorReason::InvalidAnnotations, "offset is not a UTF-8 character boundary",
                ));
            }
        }
    }
    Ok(ranges)
}

fn check_bindings(root: &Value, ranges: &HashMap<&str, &Value>) -> Result<(), TreeError> {
    let mut seen = HashSet::new();
    let mut pending = vec![(root, String::new())];
    while let Some((value, path)) = pending.pop() {
        match value {
            Value::Array(items) => pending.extend(
                items
                    .iter()
                    .enumerate()
                    .map(|(i, value)| (value, format!("{path}/{i}"))),
            ),
            Value::Object(map) => {
                if value.get("type").is_some()
                    && let Some(ids) = value
                        .pointer("/data/carve.annotation/ids")
                        .and_then(Value::as_array)
                {
                    for id in ids.iter().filter_map(Value::as_str) {
                        if !seen.insert(id) {
                            continue;
                        }
                        let range = ranges.get(id).ok_or_else(|| {
                            refuse(
                                &format!("{path}/data/carve.annotation"),
                                TreeErrorReason::InvalidAnnotations, "annotation has no range",
                            )
                        })?;
                        if !["start", "end"]
                            .iter()
                            .filter_map(|side| range.get(*side)?.get("path")?.as_str())
                            .any(|endpoint| under(endpoint, &path))
                        {
                            return Err(refuse(
                                &format!("{path}/data/carve.annotation"),
                                TreeErrorReason::InvalidAnnotations, "range has no endpoint on this node or a descendant",
                            ));
                        }
                    }
                }
                pending.extend(
                    map.iter()
                        .filter(|(key, _)| {
                            !matches!(
                                key.as_str(),
                                "data"
                                    | "props"
                                    | "payload"
                                    | "source"
                                    | "resources"
                                    | "extensions"
                            )
                        })
                        .map(|(key, value)| {
                            (
                                value,
                                format!("{path}/{}", key.replace('~', "~0").replace('/', "~1")),
                            )
                        }),
                );
            }
            _ => {}
        }
    }
    Ok(())
}

/// Checks the supplied range schema and its binding to the already accepted tree.
pub(crate) fn check_annotations(
    root: &Value,
    annotations: &Value,
    extensions: &[crate::api::extension::ExtensionDeclaration],
) -> Result<(), TreeError> {
    let ranges = checked_ranges(root, annotations, extensions)?;
    check_bindings(root, &ranges)
}
