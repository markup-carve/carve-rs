//! The version-2 source-layout record (C2-L-007) as a public value.

use super::Error;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

/// A version-2 source-layout record: how the author spelled the document,
/// beside its tree (C2-A-003, `layout-schema.json`). carve-js names the same
/// record `SourceLayout`.
///
/// A value of this type has passed the record reader (C2-L-058): build one
/// with [`validate_layout`](super::validate_layout), [`SourceLayout::from_json`]
/// or deserialization, or take it from a parse or migration.
#[derive(Debug, Clone, PartialEq)]
pub struct SourceLayout(Value);

impl SourceLayout {
    /// A record the engine built, so already in the schema.
    pub(crate) fn built(value: Value) -> Self {
        Self(value)
    }

    /// Reads the JSON text of a record.
    ///
    /// # Errors
    ///
    /// [`Error::Layout`] for text that is no JSON or a record the reader refuses.
    pub fn from_json(json: &str) -> Result<Self, Error> {
        let value = serde_json::from_str(json).map_err(|error| {
            Error::layout(
                "",
                super::LayoutErrorReason::InvalidRecord,
                format!("is not JSON: {error}"),
            )
        })?;
        super::validate_layout(value)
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

impl TryFrom<Value> for SourceLayout {
    type Error = Error;

    fn try_from(value: Value) -> Result<Self, Error> {
        super::validate_layout(value)
    }
}

impl Serialize for SourceLayout {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for SourceLayout {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        super::validate_layout(value).map_err(serde::de::Error::custom)
    }
}
