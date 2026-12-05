//! Extension declarations accepted by the tree reader.

use super::{TreeError, reader};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::OnceLock;

static CATALOG: OnceLock<Value> = OnceLock::new();

pub(crate) fn extension_names(root: &Value) -> Result<HashMap<String, Value>, TreeError> {
    extension_names_with(root, &[])
}

pub(super) fn extension_names_with(
    root: &Value,
    extensions: &[crate::api::extension::ExtensionDeclaration],
) -> Result<HashMap<String, Value>, TreeError> {
    let mut names = HashMap::new();
    for (i, decl) in root["extensions"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
    {
        let name = decl["name"].as_str().unwrap_or("");
        if names.insert(name.to_string(), decl.clone()).is_some() {
            return Err(reader(
                &format!("/extensions/{i}"),
                "duplicate extension declaration",
            ));
        }
        if decl["required"].as_bool() == Some(true) && !known_extension(decl, extensions) {
            return Err(reader(
                &format!("/extensions/{i}"),
                "unknown required extension",
            ));
        }
        if name == "carve.identity"
            && decl["version"] == "1"
            && (decl["required"] != false
                || decl["slots"]
                    .as_array()
                    .is_none_or(|slots| !slots.is_empty()))
        {
            return Err(reader(
                "/extensions",
                "carve.identity version 1 must be optional and have no slots",
            ));
        }
        if name == "carve.range"
            && decl["version"] == "1"
            && (decl["required"] != false
                || decl["slots"]
                    .as_array()
                    .is_none_or(|slots| !slots.is_empty()))
        {
            return Err(reader(
                "/extensions",
                "carve.range version 1 must be optional and have no slots",
            ));
        }
    }
    Ok(names)
}

fn known_extension(
    declaration: &Value,
    extensions: &[crate::api::extension::ExtensionDeclaration],
) -> bool {
    if extensions.iter().any(|registered| {
        declaration["name"].as_str() == Some(registered.name.as_str())
            && declaration["version"].as_str() == Some(registered.version.as_str())
            && declaration["slots"].as_array().is_some_and(|slots| {
                slots
                    .iter()
                    .map(Value::as_str)
                    .eq(registered.slots.iter().map(|slot| Some(slot.as_str())))
            })
    }) {
        return true;
    }
    let catalog = CATALOG.get_or_init(|| {
        serde_json::from_str(include_str!("../../spec-data/extensions.json")).unwrap_or(Value::Null)
    });
    catalog["extensions"].as_array().is_some_and(|rows| {
        rows.iter().any(|row| {
            declaration["name"] == row["name"]
                && declaration["version"] == row["version"]
                && declaration["slots"] == row["slotOrder"]
        })
    })
}
