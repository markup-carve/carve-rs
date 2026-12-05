//! C2-A-224 and C2-A-225: declared host ids belong to tree nodes, in slot order.

use super::{TreeError, reader, schema};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

fn slots() -> &'static Value {
    static SLOTS: OnceLock<Value> = OnceLock::new();
    SLOTS.get_or_init(|| {
        serde_json::from_str(include_str!("../../spec-data/node-slots.json")).unwrap_or(Value::Null)
    })
}

pub(super) fn check_value(value: &Value, path: &str) -> Result<(), TreeError> {
    let Some(fields) = value.as_object() else {
        return Err(schema(path, "identity value is not an object"));
    };
    for key in fields.keys() {
        if key != "id" {
            return Err(schema(&format!("{path}/{key}"), "unknown identity field"));
        }
    }
    let Some(id) = fields.get("id").and_then(Value::as_str) else {
        return Err(schema(&format!("{path}/id"), "identity id is not a string"));
    };
    if id.is_empty() {
        return Err(schema(&format!("{path}/id"), "identity id is empty"));
    }
    Ok(())
}

pub(super) fn check(root: &Value, declarations: &HashMap<String, Value>) -> Result<(), TreeError> {
    if declarations
        .get("carve.identity")
        .is_none_or(|d| d["version"] != "1")
    {
        return Ok(());
    }
    let mut seen = HashSet::new();
    let mut pending = vec![(root, String::new())];
    while let Some((node, path)) = pending.pop() {
        if let Some(id) = node
            .pointer("/data/carve.identity/id")
            .and_then(Value::as_str)
            && !seen.insert(id)
        {
            return Err(reader(
                &format!("{path}/data/carve.identity/id"),
                "duplicate node identity",
            ));
        }
        let Some(kind) = node["type"].as_str() else {
            continue;
        };
        let Some(order) = slots()
            .get("nodes")
            .and_then(|nodes| nodes.get(kind))
            .and_then(Value::as_array)
        else {
            continue;
        };
        let mut children = Vec::new();
        for slot in order.iter().filter_map(Value::as_str) {
            collect_slot(node, &path, slot, declarations, &mut children);
        }
        pending.extend(children.into_iter().rev());
    }
    Ok(())
}

fn collect_slot<'a>(
    node: &'a Value,
    path: &str,
    slot: &str,
    declarations: &HashMap<String, Value>,
    children: &mut Vec<(&'a Value, String)>,
) {
    if slot == "slots.*" {
        let Some(name) = node["name"].as_str() else {
            return;
        };
        let Some(order) = declarations.get(name).and_then(|d| d["slots"].as_array()) else {
            return;
        };
        for key in order.iter().filter_map(Value::as_str) {
            if let Some(items) = node["slots"].get(key).and_then(Value::as_array) {
                for (i, item) in items.iter().enumerate() {
                    children.push((item, format!("{path}/slots/{}/{i}", escape(key))));
                }
            }
        }
        return;
    }
    let mut parts = slot.split('.');
    collect_parts(node, path, &mut parts, children);
}

fn collect_parts<'a>(
    value: &'a Value,
    path: &str,
    parts: &mut std::str::Split<'_, char>,
    children: &mut Vec<(&'a Value, String)>,
) {
    let Some(part) = parts.next() else {
        if value["type"].is_string() {
            children.push((value, path.to_string()));
        } else if let Some(items) = value.as_array() {
            for (i, item) in items.iter().enumerate() {
                if item["type"].is_string() {
                    children.push((item, format!("{path}/{i}")));
                }
            }
        } else if value["kind"].is_string() {
            collect_metadata_value(value, path, children);
        }
        return;
    };
    if part == "*" {
        if let Some(items) = value.as_array() {
            for (i, item) in items.iter().enumerate() {
                collect_parts(item, &format!("{path}/{i}"), &mut parts.clone(), children);
            }
        } else if let Some(map) = value.as_object() {
            for name in map.keys() {
                if let Some(item) = map.get(name) {
                    collect_parts(
                        item,
                        &format!("{path}/{}", escape(name)),
                        &mut parts.clone(),
                        children,
                    );
                }
            }
        }
    } else if let Some(item) = value.get(part) {
        collect_parts(item, &format!("{path}/{part}"), parts, children);
    }
}

/// Metadata values recurse through list/map wrappers before reaching node arrays.
fn collect_metadata_value<'a>(
    value: &'a Value,
    path: &str,
    children: &mut Vec<(&'a Value, String)>,
) {
    let mut pending = vec![(value, path.to_string())];
    while let Some((entry, at)) = pending.pop() {
        match entry["kind"].as_str() {
            Some("inlines" | "blocks") => {
                if let Some(items) = entry["value"].as_array() {
                    children.extend(
                        items
                            .iter()
                            .enumerate()
                            .map(|(i, node)| (node, format!("{at}/value/{i}"))),
                    );
                }
            }
            Some("list") => {
                if let Some(items) = entry["value"].as_array() {
                    pending.extend(
                        items
                            .iter()
                            .enumerate()
                            .rev()
                            .map(|(i, item)| (item, format!("{at}/value/{i}"))),
                    );
                }
            }
            Some("map") => {
                if let Some(map) = entry["value"].as_object() {
                    pending.extend(
                        map.iter()
                            .rev()
                            .map(|(key, item)| (item, format!("{at}/value/{}", escape(key)))),
                    );
                }
            }
            _ => {}
        }
    }
}

fn escape(token: &str) -> String {
    token.replace('~', "~0").replace('/', "~1")
}
