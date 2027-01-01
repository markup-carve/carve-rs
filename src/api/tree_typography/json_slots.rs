//! Node slots that the owned tree keeps as JSON: metadata, extension slots and a citation locator.
//! Their paths are the dotted rows of `data/node-slots.json`.

use super::transform_lists;
use crate::api::extensions::QuoteCharacters;
use crate::ast::owned::{Children, Node};
use serde_json::{Map, Value};

/// The metadata paths of every node.
pub(super) const METADATA: &[&str] = &[
    "title",
    "subtitle",
    "bibliography.title",
    "bibliography.containerTitle",
];

/// The metadata paths only a document has.
pub(super) const DOCUMENT_METADATA: &[&str] = &[
    "headers.*.children",
    "footers.*.children",
    "abstract",
    "fields.*",
];

pub(super) fn transform(value: &mut Value, key: &str, document: bool, quotes: &QuoteCharacters) {
    match key {
        "metadata" => {
            let extra = if document { DOCUMENT_METADATA } else { &[] };
            for path in METADATA.iter().chain(extra) {
                visit_path(value, path, quotes);
            }
        }
        "slots" => visit_path(value, "*", quotes),
        "locator" => visit_path(value, "children", quotes),
        _ => {}
    }
}

/// `*` at the end walks the values of an object, inside a path the entries of a list.
fn visit_path(value: &mut Value, path: &str, quotes: &QuoteCharacters) {
    if path == "fields.*" {
        if let Some(Value::Object(fields)) = value.get_mut("fields") {
            metadata_fields(fields, quotes);
        }
        return;
    }
    match path.split_once('.') {
        Some(("*", rest)) => {
            if let Value::Array(entries) = value {
                for entry in entries {
                    visit_path(entry, rest, quotes);
                }
            }
        }
        Some((name, rest)) => {
            if let Some(inner) = value.get_mut(name) {
                visit_path(inner, rest, quotes);
            }
        }
        None if path == "*" => {
            if let Value::Object(fields) = value {
                for inner in fields.values_mut() {
                    visit_nodes(inner, quotes);
                }
            }
        }
        None => {
            if let Some(inner) = value.get_mut(path) {
                visit_nodes(inner, quotes);
            }
        }
    }
}

/// A metadata field holds nodes when its kind is `inlines` or `blocks`; a `list` or `map`
/// holds further fields.
fn metadata_fields(fields: &mut Map<String, Value>, quotes: &QuoteCharacters) {
    for field in fields.values_mut() {
        metadata_value(field, quotes);
    }
}

fn metadata_value(field: &mut Value, quotes: &QuoteCharacters) {
    let kind = field
        .get("kind")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let Some(inner) = field.get_mut("value") else {
        return;
    };
    match (kind.as_str(), inner) {
        ("inlines" | "blocks", inner) => visit_nodes(inner, quotes),
        ("list", Value::Array(items)) => {
            for item in items {
                metadata_value(item, quotes);
            }
        }
        ("map", Value::Object(fields)) => metadata_fields(fields, quotes),
        _ => {}
    }
}

/// Rewrites a node or a node list held as JSON; a value that reads as neither stays as it is.
fn visit_nodes(value: &mut Value, quotes: &QuoteCharacters) {
    if value.is_object() {
        if let Ok(mut node) = <Node as crate::ast::owned::Wire>::de(&*value) {
            transform_lists(std::slice::from_mut(&mut node), quotes);
            write_back(value, &node);
        }
    } else if let Ok(mut children) = <Children as crate::ast::owned::Wire>::de(&*value) {
        transform_lists(&mut children, quotes);
        write_back(value, &children);
    }
}

fn write_back(value: &mut Value, nodes: &(impl crate::ast::owned::WireSer + ?Sized)) {
    if let Ok(written) = crate::ast::owned::to_value(nodes) {
        *value = written;
    }
}
