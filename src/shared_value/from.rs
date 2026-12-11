//! Conversions into the importer's value.

use super::{Key, Map, Value};
use std::borrow::Cow;

impl From<serde_json::Value> for Value {
    fn from(value: serde_json::Value) -> Self {
        match value {
            serde_json::Value::Null => Self::Null,
            serde_json::Value::Bool(b) => Self::Bool(b),
            serde_json::Value::Number(n) => Self::Number(n),
            serde_json::Value::String(s) => Self::String(Cow::Owned(s)),
            serde_json::Value::Array(items) => {
                Self::Array(items.into_iter().map(Self::from).collect())
            }
            serde_json::Value::Object(map) => {
                let mut entries: Vec<(Key, Self)> = map
                    .into_iter()
                    .map(|(k, v)| (Key::from(k), Self::from(v)))
                    .collect();
                // Sorted already unless a dependency turns on `preserve_order`.
                entries.sort_by(|(a, _), (b, _)| a.as_str().cmp(b.as_str()));
                Self::Object(Map::from_entries(entries))
            }
        }
    }
}

/// `s`, borrowed from the schema where it is a node type name.
fn text(s: &str) -> Cow<'static, str> {
    crate::ast::owned::Node::tag_index(s)
        .and_then(|at| crate::ast::owned::NODE_TYPES.get(usize::from(at)))
        .map_or_else(|| Cow::Owned(s.to_owned()), |name| Cow::Borrowed(*name))
}

impl From<&str> for Value {
    fn from(s: &str) -> Self {
        Self::String(text(s))
    }
}

impl From<&String> for Value {
    fn from(s: &String) -> Self {
        Self::String(text(s))
    }
}

impl From<String> for Value {
    fn from(s: String) -> Self {
        Self::String(Cow::Owned(s))
    }
}

impl From<Cow<'_, str>> for Value {
    fn from(s: Cow<'_, str>) -> Self {
        match s {
            Cow::Borrowed(s) => Self::String(text(s)),
            Cow::Owned(s) => Self::String(Cow::Owned(s)),
        }
    }
}

impl From<bool> for Value {
    fn from(b: bool) -> Self {
        Self::Bool(b)
    }
}

macro_rules! from_number {
    ($($t:ty),*) => {$(
        impl From<$t> for Value {
            fn from(n: $t) -> Self {
                Self::Number(serde_json::Number::from(n))
            }
        }
    )*};
}
from_number!(u8, u16, u32, u64, usize, i8, i16, i32, i64, isize);

impl From<f64> for Value {
    fn from(n: f64) -> Self {
        serde_json::Number::from_f64(n).map_or(Self::Null, Self::Number)
    }
}

impl<T: Into<Self>> From<Vec<T>> for Value {
    fn from(items: Vec<T>) -> Self {
        Self::Array(items.into_iter().map(Into::into).collect())
    }
}

impl From<&Self> for Value {
    fn from(value: &Self) -> Self {
        value.clone()
    }
}

impl From<&[Self]> for Value {
    fn from(items: &[Self]) -> Self {
        Self::Array(items.to_vec())
    }
}

impl From<Map> for Value {
    fn from(map: Map) -> Self {
        Self::Object(map)
    }
}

impl<T: Into<Self>> From<Option<T>> for Value {
    fn from(value: Option<T>) -> Self {
        value.map_or(Self::Null, Into::into)
    }
}
