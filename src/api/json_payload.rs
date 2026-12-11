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
