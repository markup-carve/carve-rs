//! An opaque JSON payload at typed API boundaries.

use serde::{Deserialize, Serialize};

/// A JSON value whose shape is owned by a host extension or a patch target.
/// It is distinct from the fixed shape of the surrounding record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
        self.0
    }
}
