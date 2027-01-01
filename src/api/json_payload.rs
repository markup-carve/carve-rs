//! An opaque JSON payload at typed API boundaries.

use serde::{Deserialize, Serialize};

/// A JSON value whose shape is owned by a host extension or a patch target.
/// It is distinct from the fixed shape of the surrounding record.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
#[non_exhaustive]
pub struct JsonPayload(serde_json::Value);

impl JsonPayload {
    /// Reads an arbitrary JSON value.
    #[must_use]
    pub fn from_value(value: serde_json::Value) -> Self {
        Self(value)
    }

    /// Returns the JSON value at the wire boundary.
    #[must_use]
    pub fn as_value(&self) -> &serde_json::Value {
        &self.0
    }

    /// Returns the owned JSON value at the wire boundary.
    #[must_use]
    pub fn into_value(self) -> serde_json::Value {
        let mut value = self;
        std::mem::take(&mut value.0)
    }
}

impl Clone for JsonPayload {
    fn clone(&self) -> Self {
        Self(clone_value_iteratively(&self.0))
    }
}

impl Drop for JsonPayload {
    fn drop(&mut self) {
        drop_value_iteratively(std::mem::take(&mut self.0));
    }
}

/// Copy the JSON of a node that may hold a chain of includes: the host sizes the stack on WASM.
pub(crate) fn copy_tree(root: &serde_json::Value) -> serde_json::Value {
    if cfg!(target_family = "wasm") {
        clone_value_iteratively(root)
    } else {
        root.clone()
    }
}

/// [`copy_tree`] of each node of a list.
pub(crate) fn copy_nodes(nodes: &[serde_json::Value]) -> Vec<serde_json::Value> {
    nodes.iter().map(copy_tree).collect()
}

/// [`copy_tree`] of the fields of a node.
pub(crate) fn copy_fields(
    fields: &serde_json::Map<String, serde_json::Value>,
) -> serde_json::Value {
    let copied = |(key, value): (&String, &serde_json::Value)| (key.clone(), copy_tree(value));
    serde_json::Value::Object(fields.iter().map(copied).collect())
}

/// A block extension node with its lists moved in: `json!` copies what it is given, a level of it per stack frame.
pub(crate) fn block_extension<const N: usize>(
    name: &str,
    slots: [(&str, Vec<serde_json::Value>); N],
    fallback: Vec<serde_json::Value>,
) -> serde_json::Map<String, serde_json::Value> {
    let slots: serde_json::Map<_, _> = slots
        .into_iter()
        .map(|(name, nodes)| (name.to_string(), nodes.into()))
        .collect();
    let fields: [(&str, serde_json::Value); 6] = [
        ("type", "block_extension".into()),
        ("name", name.into()),
        ("version", "1".into()),
        ("children", Vec::<serde_json::Value>::new().into()),
        ("slots", slots.into()),
        ("fallback", fallback.into()),
    ];
    fields
        .map(|(key, value)| (key.to_string(), value))
        .into_iter()
        .collect()
}

/// Copy a JSON value without recursing through opaque host data.
pub(crate) fn clone_value_iteratively(root: &serde_json::Value) -> serde_json::Value {
    use serde_json::{Map, Value};
    enum Frame<'a> {
        Array(std::slice::Iter<'a, Value>, Vec<Value>),
        Object(serde_json::map::Iter<'a>, Map<String, Value>, String),
    }

    let mut frames = Vec::new();
    let mut next = Some(root);
    let mut built = Value::Null;
    loop {
        if let Some(value) = next.take() {
            match value {
                Value::Array(items) if !items.is_empty() => {
                    let mut iter = items.iter();
                    if let Some(first) = iter.next() {
                        frames.push(Frame::Array(iter, Vec::with_capacity(items.len())));
                        next = Some(first);
                        continue;
                    }
                }
                Value::Object(map) if !map.is_empty() => {
                    let mut iter = map.iter();
                    if let Some((key, first)) = iter.next() {
                        frames.push(Frame::Object(iter, Map::new(), key.clone()));
                        next = Some(first);
                        continue;
                    }
                }
                _ => {}
            }
            built = value.clone();
        }
        match frames.last_mut() {
            Some(Frame::Array(iter, items)) => {
                items.push(std::mem::take(&mut built));
                if let Some(child) = iter.next() {
                    next = Some(child);
                    continue;
                }
                built = Value::Array(std::mem::take(items));
            }
            Some(Frame::Object(iter, map, key)) => {
                map.insert(std::mem::take(key), std::mem::take(&mut built));
                if let Some((name, child)) = iter.next() {
                    key.clone_from(name);
                    next = Some(child);
                    continue;
                }
                built = Value::Object(std::mem::take(map));
            }
            None => return built,
        }
        frames.pop();
    }
}

/// Drop nested JSON without using the call stack for each level.
pub(crate) fn drop_value_iteratively(root: serde_json::Value) {
    use serde_json::Value;
    let mut pending = vec![root];
    while let Some(mut value) = pending.pop() {
        match &mut value {
            Value::Array(items) => pending.extend(std::mem::take(items)),
            Value::Object(map) => pending.extend(std::mem::take(map).into_values()),
            _ => {}
        }
    }
}
