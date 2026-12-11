//! Typed C2-A-203 annotation sidecar records.

use super::{Error, JsonPayload, TreeErrorReason};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A point in a node's annotation text, measured in UTF-8 bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[non_exhaustive]
pub struct AnnotationEndpoint {
    /// RFC 6901 path to the node.
    pub path: String,
    /// Byte offset in the node's annotation text.
    pub offset: u64,
}

impl AnnotationEndpoint {
    /// An endpoint at `offset` bytes into the node at `path`.
    #[must_use]
    pub fn new(path: impl Into<String>, offset: u64) -> Self {
        Self {
            path: path.into(),
            offset,
        }
    }
}

/// One named annotation range.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[non_exhaustive]
pub struct AnnotationRange {
    /// Unique range identifier.
    pub id: String,
    /// First endpoint.
    pub start: AnnotationEndpoint,
    /// Last endpoint.
    pub end: AnnotationEndpoint,
    /// Extension-owned data, checked against declarations by the tree reader.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<BTreeMap<String, JsonPayload>>,
}

impl AnnotationRange {
    /// A named range with no extension data.
    #[must_use]
    pub fn new(id: impl Into<String>, start: AnnotationEndpoint, end: AnnotationEndpoint) -> Self {
        Self {
            id: id.into(),
            start,
            end,
            data: None,
        }
    }
}

/// The annotation sidecar supplied to a tree reader.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[non_exhaustive]
pub struct AnnotationRanges {
    /// Ranges in source order.
    pub ranges: Vec<AnnotationRange>,
}

impl AnnotationRanges {
    /// A sidecar with ranges in source order.
    #[must_use]
    pub fn new(ranges: Vec<AnnotationRange>) -> Self {
        Self { ranges }
    }

    /// Reads the JSON wire form, keeping the sidecar's schema errors.
    ///
    /// # Errors
    ///
    /// [`Error::Tree`] if the sidecar does not have the C2-A-203 shape.
    pub fn from_value(value: serde_json::Value) -> Result<Self, Error> {
        crate::reader::validate_annotation_shape(&value)?;
        serde_json::from_value(value).map_err(|error| {
            crate::reader::TreeError::new(
                "",
                TreeErrorReason::InvalidAnnotations,
                error.to_string(),
            )
            .into()
        })
    }

    /// Returns the JSON wire form.
    #[must_use]
    pub fn to_value(&self) -> serde_json::Value {
        let ranges = self.ranges.iter().map(|range| {
            let endpoint = |point: &AnnotationEndpoint| {
                serde_json::json!({"path": point.path, "offset": point.offset})
            };
            let mut item = serde_json::json!({
                "id": range.id,
                "start": endpoint(&range.start),
                "end": endpoint(&range.end)
            });
                if let Some(data) = &range.data
                    && let Some(fields) = item.as_object_mut() {
                    fields.insert("data".into(), serde_json::Value::Object(data.iter().map(|(key, value)| {
                        (key.clone(), value.as_value().clone())
                    }).collect()));
            }
            item
        }).collect::<Vec<_>>();
        serde_json::json!({"ranges": ranges})
    }
}
