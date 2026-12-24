//! C2-X-031, C2-X-038 and C2-X-046: the catalog rules of an extension the caller registers, checked in
//! addition to the tree's own declaration of slot names. Another extension is unknown (C2-X-004).

use super::{TreeError, TreeErrorReason, definitions, refuse};
use crate::api::extension::ExtensionDeclaration;
use serde_json::Value;
use std::sync::OnceLock;

struct Visit<'a> {
    value: &'a Value,
    path: String,
    depth: usize,
    parent_slot: Option<(&'a str, &'a str)>,
}

fn catalog() -> &'static Value {
    static CATALOG: OnceLock<Value> = OnceLock::new();
    CATALOG.get_or_init(|| {
        serde_json::from_str(include_str!("../../spec-data/extensions.json")).unwrap_or(Value::Null)
    })
}

pub(super) fn validate(
    root: &Value,
    extensions: &[ExtensionDeclaration],
) -> Result<(), TreeError> {
    let mut pending = vec![Visit {
        value: root,
        path: String::new(),
        depth: 0,
        parent_slot: None,
    }];
    while let Some(visit) = pending.pop() {
        match visit.value {
            Value::Array(items) => {
                pending.extend(items.iter().enumerate().map(|(i, value)| Visit {
                    value,
                    path: format!("{}/{i}", visit.path),
                    depth: visit.depth,
                    parent_slot: visit.parent_slot,
                }));
            }
            Value::Object(fields) => {
                let name = visit.value["name"].as_str();
                let qualified = matches!(
                    visit.value["type"].as_str(),
                    Some("inline_extension" | "block_extension")
                ) && name.is_some_and(|name| name.contains('.'));
                let depth = visit.depth + usize::from(qualified);
                if depth > 32 {
                    return Err(refuse(
                        &visit.path,
                        TreeErrorReason::TooDeep, "qualified extension nesting exceeds 32 levels",
                    ));
                }
                if qualified {
                    if let Some(claim) = Claim::of(visit.value, extensions) {
                        check_node(claim, &visit.path, visit.parent_slot)?;
                    }
                    push_slots(visit.value, &visit.path, depth, &mut pending);
                }
                for (key, value) in fields {
                    if matches!(key.as_str(), "slots" | "data" | "props") {
                        continue;
                    }
                    pending.push(Visit {
                        value,
                        path: format!("{}/{key}", visit.path),
                        depth,
                        parent_slot: None,
                    });
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn push_slots<'a>(node: &'a Value, path: &str, depth: usize, pending: &mut Vec<Visit<'a>>) {
    let Some(name) = node["name"].as_str() else {
        return;
    };
    for (slot, items) in node["slots"]
        .as_object()
        .into_iter()
        .flat_map(|slots| slots.iter())
    {
        pending.push(Visit {
            value: items,
            path: format!("{path}/slots/{slot}"),
            depth,
            parent_slot: Some((name, slot)),
        });
    }
}

/// An extension node and the catalog rule of its registered extension.
#[derive(Clone, Copy)]
struct Claim<'a> {
    node: &'a Value,
    rule: &'a Value,
}

impl<'a> Claim<'a> {
    fn of(node: &'a Value, extensions: &[ExtensionDeclaration]) -> Option<Self> {
        let name = node["name"].as_str()?;
        let rule = catalog()["extensions"]
            .as_array()?
            .iter()
            .find(|rule| rule["name"] == name && rule["version"] == node["version"])?;
        // A member such as `carve.tab` is known with its parent, too.
        let parent = rule.pointer("/parent/name");
        extensions
            .iter()
            .any(|known| {
                rule["version"] == known.version
                    && (known.name == name || parent.is_some_and(|parent| *parent == known.name))
            })
            .then_some(Self { node, rule })
    }
}

fn check_node(
    claim: Claim<'_>,
    path: &str,
    parent_slot: Option<(&str, &str)>,
) -> Result<(), TreeError> {
    let Claim { node, rule } = claim;
    if let Some(parent) = rule.get("parent")
        && parent_slot
            != Some((
                parent["name"].as_str().unwrap_or(""),
                parent["slot"].as_str().unwrap_or(""),
            ))
    {
        return Err(refuse(
            path,
            TreeErrorReason::InvalidExtension, "extension is outside its registered parent slot",
        ));
    }
    check_props(claim, path)?;
    check_slot_names(claim, path)?;
    for (slot, spec) in rule["slots"]
        .as_object()
        .into_iter()
        .flat_map(|slots| slots.iter())
    {
        let items = node
            .get("slots")
            .and_then(|slots| slots.get(slot))
            .and_then(Value::as_array);
        if items.is_none() && spec["optional"] != true {
            return Err(refuse(path, TreeErrorReason::InvalidExtension, "required extension slot is missing"));
        }
        if let Some(items) = items {
            if items.len()
                < usize::try_from(spec["minItems"].as_u64().unwrap_or(0)).unwrap_or(usize::MAX)
            {
                return Err(refuse(
                    &format!("{path}/slots/{slot}"),
                    TreeErrorReason::InvalidExtension, "extension slot has too few items",
                ));
            }
            for (i, item) in items.iter().enumerate() {
                if !slot_item_matches(item, spec) {
                    return Err(refuse(
                        &format!("{path}/slots/{slot}/{i}"),
                        TreeErrorReason::InvalidExtension, "extension slot item has the wrong kind",
                    ));
                }
            }
        }
    }
    Ok(())
}

fn check_props(Claim { node, rule }: Claim<'_>, path: &str) -> Result<(), TreeError> {
    let name = node["name"].as_str().unwrap_or("");
    for key in node["props"]
        .as_object()
        .into_iter()
        .flat_map(|props| props.keys())
    {
        if rule["props"].get(key).is_none() && !standard_inline_prop(name, key) {
            return Err(refuse(
                &format!("{path}/props"),
                TreeErrorReason::InvalidExtension, "unregistered extension prop",
            ));
        }
    }
    Ok(())
}

/// The standard wiki and citation matchers register these properties in their
/// host definitions. The pinned extension catalog lists their source forms but
/// leaves their property maps empty, so the reader must retain the built-in
/// definitions when it validates a tree without a host instance.
fn standard_inline_prop(name: &str, key: &str) -> bool {
    matches!(
        (name, key),
        ("carve.wiki", "target") | ("carve.cite", "keys" | "refs")
    )
}

fn check_slot_names(Claim { node, rule }: Claim<'_>, path: &str) -> Result<(), TreeError> {
    for slot in node["slots"]
        .as_object()
        .into_iter()
        .flat_map(|slots| slots.keys())
    {
        if rule["slots"].get(slot).is_none() {
            return Err(refuse(
                &format!("{path}/slots/{slot}"),
                TreeErrorReason::InvalidExtension, "unregistered extension slot",
            ));
        }
    }
    Ok(())
}

fn slot_item_matches(item: &Value, spec: &Value) -> bool {
    let kind = item["type"].as_str().unwrap_or("");
    match spec["kind"].as_str().unwrap_or("") {
        "block_extension" => kind == "block_extension" && item["name"] == spec["name"],
        "inline_extension" => kind == "inline_extension" && item["name"] == spec["name"],
        "block" => in_ast_category(kind, "document"),
        "inline" => in_ast_category(kind, "paragraph"),
        _ => false,
    }
}

fn in_ast_category(kind: &str, host: &str) -> bool {
    let Ok(defs) = definitions() else {
        return false;
    };
    defs.pointer(&format!("/$defs/{host}/properties/children/items/oneOf"))
        .and_then(Value::as_array)
        .is_some_and(|items| {
            items
                .iter()
                .any(|item| item["$ref"] == format!("#/$defs/{kind}"))
        })
}

#[cfg(test)]
mod tests {
    use super::{Claim, check_node};
    use crate::api::extension::ExtensionDeclaration;
    use crate::reader::TreeError;
    use serde_json::json;

    #[test]
    fn c2_x_038_registered_slots_reject_undeclared_names() {
        let node = json!({
            "type": "block_extension",
            "name": "carve.tabs",
            "version": "1",
            "slots": {"tabs": [], "extra": []}
        });
        let known = [ExtensionDeclaration::new("carve.tabs", "1")];
        let checked = Claim::of(&node, &known).map(|claim| check_node(claim, "/node", None));
        assert!(matches!(
            checked,
            Some(Err(TreeError { path, message, .. }))
                if path == "/node/slots/extra" && message == "unregistered extension slot"
        ));
    }
}
