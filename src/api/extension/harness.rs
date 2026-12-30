//! The document transforms of the conformance host's `documentTransforms`
//! (`api::json`), which need no host code.

use super::{DocumentTransform, EngineTransform, Error, Tree, Value};

/// A conformance-harness transform with no host code: inserts `node` after the node at the JSON
/// pointer `after` (the `documentTransforms` form of the conformance host).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct InsertTransform {
    pub(crate) after: String,
    pub(crate) node: Value,
}

impl EngineTransform for InsertTransform {}

impl DocumentTransform for InsertTransform {
    fn transform(&self, view: Tree) -> Result<Tree, Error> {
        let mut value: Value = crate::api::deep_json(&crate::api::encode_tree(&view))
            .map_err(|e| Error::option("documentTransforms", e.to_string()))?;
        let missing = || Error::option("documentTransforms", format!("no node at {}", self.after));
        let (parent, index) = self.after.rsplit_once('/').ok_or_else(missing)?;
        let index: usize = index.parse().map_err(|_| missing())?;
        let list = value
            .pointer_mut(parent)
            .and_then(Value::as_array_mut)
            .filter(|l| index < l.len())
            .ok_or_else(missing)?;
        list.insert(index + 1, self.node.clone());
        let mut next = Tree::from_value(&value)?;
        next.set_file(view.top.clone());
        Ok(next)
    }
}

/// A conformance host action that sets the `value` of the node at `after`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SetValueTransform {
    pub(crate) after: String,
    pub(crate) value: String,
}

impl EngineTransform for SetValueTransform {}

impl DocumentTransform for SetValueTransform {
    fn transform(&self, view: Tree) -> Result<Tree, Error> {
        let mut value: Value = crate::api::deep_json(&crate::api::encode_tree(&view))
            .map_err(|e| Error::option("documentTransforms", e.to_string()))?;
        let node = value
            .pointer_mut(&self.after)
            .filter(|n| n.get("value").is_some())
            .ok_or_else(|| {
                Error::option("documentTransforms", format!("no value at {}", self.after))
            })?;
        node["value"] = Value::from(self.value.clone());
        let mut next = Tree::from_value(&value)?;
        next.set_file(view.top.clone());
        Ok(next)
    }
}

/// A conformance host action that sets a heading's level after the core shift.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SetLevelTransform {
    pub(crate) after: String,
    pub(crate) level: i64,
}

impl EngineTransform for SetLevelTransform {}

impl DocumentTransform for SetLevelTransform {
    fn transform(&self, view: Tree) -> Result<Tree, Error> {
        let mut value: Value = crate::api::deep_json(&crate::api::encode_tree(&view))
            .map_err(|e| Error::option("documentTransforms", e.to_string()))?;
        let missing = || {
            Error::option(
                "documentTransforms",
                format!("no heading at {}", self.after),
            )
        };
        let heading = value.pointer_mut(&self.after).ok_or_else(missing)?;
        if heading.get("type").and_then(Value::as_str) != Some("heading") {
            return Err(missing());
        }
        heading["level"] = Value::from(self.level);
        let mut next = Tree::from_value(&value)?;
        next.set_file(view.top.clone());
        Ok(next)
    }
}
