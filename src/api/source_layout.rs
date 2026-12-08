//! The version-2 source-layout record (C2-L-007) as a public value.

use super::Error;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

/// A version-2 source-layout record: how the author spelled the document,
/// beside its tree (C2-A-003, `layout-schema.json`). carve-js names the same
/// record `SourceLayout`.
///
/// A supplied record is read when a writer takes it (C2-W-001, C2-L-058):
/// [`Carve::write`](super::Carve::write) refuses a malformed one with
/// [`Error::Layout`], judging each fact by the type of the node its entry
/// names in the tree. Building the value checks nothing beyond JSON.
#[derive(Debug, Clone, PartialEq)]
pub struct SourceLayout(Value);

impl SourceLayout {
    /// A record the engine built.
    pub(crate) fn built(value: Value) -> Self {
        Self(value)
    }

    /// Reads the JSON text of a record.
    ///
    /// # Errors
    ///
    /// [`Error::Layout`] for text that is no JSON.
    pub fn from_json(json: &str) -> Result<Self, Error> {
        let value = serde_json::from_str(json).map_err(|error| {
            Error::layout(
                "",
                super::LayoutErrorReason::InvalidRecord,
                format!("is not JSON: {error}"),
            )
        })?;
        Ok(Self(value))
    }

    /// The record as a JSON value.
    #[must_use]
    pub fn as_value(&self) -> &Value {
        &self.0
    }

    /// The record as an owned JSON value.
    #[must_use]
    pub fn into_value(self) -> Value {
        self.0
    }

    /// The record as JSON text.
    #[must_use]
    pub fn to_json(&self) -> String {
        self.0.to_string()
    }
}

impl From<Value> for SourceLayout {
    fn from(value: Value) -> Self {
        Self(value)
    }
}

impl Serialize for SourceLayout {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for SourceLayout {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Value::deserialize(deserializer).map(Self)
    }
}
