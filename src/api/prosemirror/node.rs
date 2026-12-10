//! Typed editor nodes at the ProseMirror bridge boundary.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::api::Error;
use crate::api::ast;
use crate::ast::owned::wire;

pub(super) fn pm_from_value(value: Value) -> Result<PmNode, Error> {
    serde_json::from_value(value)
        .map_err(|error| Error::prosemirror_document("", format!("editor node: {error}")))
}

pub(super) fn pm_to_value(node: &PmNode) -> Result<Value, Error> {
    serde_json::to_value(node)
        .map_err(|error| Error::prosemirror_document("", format!("editor node: {error}")))
}

pub(super) fn pm_from_map(node: &Map<String, Value>) -> Result<PmNode, Error> {
    pm_from_value(node.clone().into())
}

pub(super) fn pm_to_map(node: &PmNode) -> Result<Map<String, Value>, Error> {
    match pm_to_value(node)? {
        Value::Object(map) => Ok(map),
        _ => Err(Error::prosemirror_document(
            "",
            "editor node must be an object",
        )),
    }
}

pub(super) fn ast_from_value(value: Value) -> Result<ast::Node, Error> {
    let mut value = value;
    strip_editor_pointer(&mut value);
    wire::from_value(value)
        .map_err(|error| Error::prosemirror_document("", format!("tree node: {error}")))
}

/// AST node fields that hold child nodes; arbitrary extension data is excluded.
pub(super) const AST_CHILD_FIELDS: &[&str] = &[
    "children",
    "caption",
    "title",
    "short",
    "prefix",
    "suffix",
    "fallback",
    "base",
    "annotation",
    "columns",
    "pairs",
    "longDescription",
];

fn strip_editor_pointer(value: &mut Value) {
    let Some(node) = value.as_object_mut() else {
        return;
    };
    node.remove("$pointer");
    for key in AST_CHILD_FIELDS {
        if let Some(children) = node.get_mut(*key) {
            strip_nodes(children);
        }
    }
    if let Some(slots) = node
        .get_mut("slots")
        .and_then(|value| value.as_object_mut())
    {
        for children in slots.values_mut() {
            strip_nodes(children);
        }
    }
    if let Some(locator) = node
        .get_mut("locator")
        .and_then(|value| value.as_object_mut())
        && let Some(children) = locator.get_mut("children")
    {
        strip_nodes(children);
    }
}

fn strip_nodes(value: &mut Value) {
    if let Some(children) = value.as_array_mut() {
        for child in children {
            strip_editor_pointer(child);
        }
    } else if value.as_object().is_some() {
        strip_editor_pointer(value);
    }
}

pub(super) fn ast_to_value(node: &ast::Node) -> Result<Value, Error> {
    wire::to_value(node)
        .map_err(|error| Error::prosemirror_document("", format!("tree node: {error}")))
}

pub(super) fn ast_from_map(node: &Map<String, Value>) -> Result<ast::Node, Error> {
    ast_from_value(Value::Object(node.clone()))
}

pub(super) fn ast_to_map(node: &ast::Node) -> Result<Map<String, Value>, Error> {
    match ast_to_value(node)? {
        Value::Object(map) => Ok(map),
        _ => Err(Error::prosemirror_document(
            "",
            "tree node must be an object",
        )),
    }
}

/// A ProseMirror mark. Its name is open because hosts may register marks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PmMark {
    /// The editor schema name.
    #[serde(rename = "type")]
    pub name: String,
    /// Editor attributes, including arbitrary host attributes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attrs: Option<BTreeMap<String, Value>>,
}

impl PmMark {
    /// A mark with no attributes.
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            attrs: None,
        }
    }
}

/// A ProseMirror node. Its name is open because hosts may register nodes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PmNode {
    /// The editor schema name.
    #[serde(rename = "type")]
    pub name: String,
    /// Editor attributes, including arbitrary host attributes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attrs: Option<BTreeMap<String, Value>>,
    /// Child editor nodes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<Vec<PmNode>>,
    /// Marks applied to this node's text range.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub marks: Option<Vec<PmMark>>,
    /// Text of a text node.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

impl PmNode {
    /// A node with no attributes, children, marks or text.
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            attrs: None,
            content: None,
            marks: None,
            text: None,
        }
    }
}
