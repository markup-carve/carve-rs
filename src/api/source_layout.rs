//! The version-2 source-layout record (C2-L-007) as a public value.

use super::Error;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

/// Encoding of the source carried by a layout record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum LayoutEncoding {
    /// Valid UTF-8 source.
    #[serde(rename = "utf-8")]
    Utf8,
    /// Original bytes encoded as base64.
    Base64,
}

/// Line ending form recorded by the layout walk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum LineEndings {
    /// No line endings.
    None,
    /// LF endings.
    Lf,
    /// CRLF endings.
    Crlf,
    /// CR endings.
    Cr,
    /// More than one form.
    Mixed,
}

/// Source format of a table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum TableSourceFormat {
    /// Pipe table.
    Pipe,
    /// CSV table.
    Csv,
    /// TSV table.
    Tsv,
}

/// Continuation style of a block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum ContinuationStyle {
    /// Lazy continuation.
    Lazy,
    /// Indented continuation.
    Indent,
    /// Repeated marker.
    MarkerLine,
    /// No continuation.
    None,
}

/// How an attribute line attached.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum LayoutAttachment {
    /// Attached to the preceding block.
    Preceding,
    /// Not attached.
    None,
}

/// One line wrap in a layout entry (C2-L-020).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[non_exhaustive]
pub struct LayoutWrap {
    /// Source line.
    pub line: usize,
    /// Pointer of the wrapped node.
    pub path: String,
    /// Offset in the node.
    pub offset: usize,
    /// Table row, where applicable.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub row: Option<usize>,
    /// Table column, where applicable.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub col: Option<usize>,
}

/// Source facts for one node (C2-L-009).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[non_exhaustive]
pub struct NodeLayout {
    /// Pointer to the node.
    pub path: String,
    /// Start byte offset.
    pub start_offset: usize,
    /// End byte offset.
    pub end_offset: usize,
    /// Raw marker spelling.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub marker_raw: Option<String>,
    /// Raw opener spelling.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opener_raw: Option<String>,
    /// Raw closer spelling.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub closer_raw: Option<String>,
    /// Raw metadata separator.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata_separator_raw: Option<String>,
    /// Raw reference spelling.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raw_ref: Option<String>,
    /// Marker column.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub marker_column: Option<usize>,
    /// Content column.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content_column: Option<usize>,
    /// Blank lines before the node.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blank_lines_before: Option<usize>,
    /// Blank lines after the node.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blank_lines_after: Option<usize>,
    /// Continued line count.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub continuation_lines: Option<usize>,
    /// Bare source spelling.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bare: Option<bool>,
    /// Fenced source spelling.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fenced: Option<bool>,
    /// Hard break opener spelling.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hard_break_opener: Option<bool>,
    /// Header row count.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub header_rows: Option<usize>,
    /// Table source format.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_format: Option<TableSourceFormat>,
    /// Continuation form.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub continuation_style: Option<ContinuationStyle>,
    /// Attribute attachment form.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attachment: Option<LayoutAttachment>,
    /// Wrapped table positions.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wraps: Option<Vec<LayoutWrap>>,
    /// Original include option spellings.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub option_spelling: Option<std::collections::BTreeMap<String, String>>,
}

/// The decoded version-2 layout record (C2-L-007).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[non_exhaustive]
pub struct LayoutRecord {
    /// Record version, currently 2.
    pub version: u8,
    /// Source encoding.
    pub encoding: LayoutEncoding,
    /// Original source or its base64 bytes.
    pub source: String,
    /// Line ending form.
    pub line_endings: LineEndings,
    /// Whether a byte order mark begins the source.
    pub bom: bool,
    /// Node source facts.
    pub nodes: Vec<NodeLayout>,
}

/// A version-2 source-layout record: how the author spelled the document,
/// beside its tree (C2-A-003, `layout-schema.json`). carve-js names the same
/// record `SourceLayout`.
///
/// A supplied record is read when a writer takes it (C2-W-001, C2-L-058):
/// [`Carve::write`](super::Carve::write) refuses a malformed one with
/// [`Error::Layout`], judging each fact by the type of the node its entry
/// names in the tree. Building the value checks nothing beyond JSON.
#[derive(Debug)]
pub struct SourceLayout {
    wire: Value,
    record: std::sync::OnceLock<Option<LayoutRecord>>,
}

impl SourceLayout {
    /// A record the engine built.
    pub(crate) fn built(value: Value) -> Self {
        Self::from(value)
    }

    /// Builds a layout sidecar from typed source facts.
    ///
    /// # Errors
    ///
    /// [`Error::Layout`] if the record cannot be encoded as JSON.
    pub fn from_record(record: LayoutRecord) -> Result<Self, Error> {
        let wire = serde_json::to_value(&record).map_err(|error| {
            Error::layout(
                "",
                super::LayoutErrorReason::InvalidRecord,
                format!("cannot encode layout record: {error}"),
            )
        })?;
        let layout = Self::from(wire);
        let _ = layout.record.set(Some(record));
        Ok(layout)
    }

    /// Reads the JSON text of a record.
    ///
    /// # Errors
    ///
    /// [`Error::Layout`] for text that is no JSON.
    pub fn from_json(json: &str) -> Result<Self, Error> {
        let value: Value = serde_json::from_str(json).map_err(|error| {
            Error::layout(
                "",
                super::LayoutErrorReason::InvalidRecord,
                format!("is not JSON: {error}"),
            )
        })?;
        Ok(Self::from(value))
    }

    /// The decoded record, if the supplied JSON has the layout shape. An
    /// unvalidated value may be kept until the writer reports its layout error.
    #[must_use]
    pub fn record(&self) -> Option<&LayoutRecord> {
        self.record
            .get_or_init(|| serde_json::from_value(self.wire.clone()).ok())
            .as_ref()
    }

    /// The record as a JSON value.
    #[must_use]
    pub fn as_value(&self) -> &Value {
        &self.wire
    }

    /// The record as an owned JSON value.
    #[must_use]
    pub fn into_value(self) -> Value {
        self.wire
    }

    /// The record as JSON text.
    #[must_use]
    pub fn to_json(&self) -> String {
        self.wire.to_string()
    }
}

impl From<Value> for SourceLayout {
    fn from(value: Value) -> Self {
        Self {
            wire: value,
            record: std::sync::OnceLock::new(),
        }
    }
}

impl Clone for SourceLayout {
    fn clone(&self) -> Self {
        let clone = Self::from(self.wire.clone());
        if let Some(record) = self.record.get() {
            let _ = clone.record.set(record.clone());
        }
        clone
    }
}

impl PartialEq for SourceLayout {
    fn eq(&self, other: &Self) -> bool {
        self.wire == other.wire
    }
}

impl Serialize for SourceLayout {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.wire.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for SourceLayout {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Value::deserialize(deserializer).map(Self::from)
    }
}
