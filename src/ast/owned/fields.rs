//! Schema-defined values nested in public owned AST nodes.

use super::{Children, Wire, WireSer};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

// Arena values have passed the reader or were built by the parser. The render
// view's transient origin is removed before decoding its owned AST copy.
#[allow(clippy::expect_used)]
pub(crate) fn typed_from<T, S>(value: &S) -> T
where
    T: serde::de::DeserializeOwned,
    S: serde::Serialize + ?Sized,
{
    let mut json = serde_json::to_value(value).expect("AST field serializes");
    strip_transient_origins(&mut json);
    serde_json::from_value(json).expect("AST field follows the pinned schema")
}

fn strip_transient_origins(value: &mut serde_json::Value) {
    match value {
        serde_json::Value::Object(fields) => {
            if fields
                .get("type")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|name| super::Node::tag_index(name).is_some())
            {
                fields.remove("origin");
            }
            for (key, child) in fields {
                if matches!(key.as_str(), "data" | "props" | "payload" | "source" | "attrs") {
                    continue;
                }
                strip_transient_origins(child);
            }
        }
        serde_json::Value::Array(items) => {
            for child in items {
                strip_transient_origins(child);
            }
        }
        _ => {}
    }
}

// Tree walkers keep this internal JSON round trip within validated AST fields.
#[allow(clippy::expect_used)]
pub(crate) fn with_typed_json_mut<T, F>(value: &mut T, f: F)
where
    T: serde::Serialize + serde::de::DeserializeOwned,
    F: FnOnce(&mut serde_json::Value),
{
    let mut json = serde_json::to_value(&*value).expect("AST field serializes");
    f(&mut json);
    *value = serde_json::from_value(json).expect("AST field stays schema-valid");
}

// Every public field type below has a total serializer to the AST wire shape.
#[allow(clippy::expect_used)]
pub(crate) fn typed_to_arena_json<'a, T: Serialize + ?Sized>(
    arena: &'a crate::Arena,
    value: &T,
) -> &'a serde_json::Value {
    arena.json(serde_json::to_value(value).expect("typed AST field serializes"))
}


#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
/// A node's text direction (C2-A-027).
pub enum Dir {
    /// Left to right.
    Ltr,
    /// Right to left.
    Rtl,
    /// Inferred from the text.
    Auto,
}

impl Dir {
    /// The AST JSON spelling.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ltr => "ltr",
            Self::Rtl => "rtl",
            Self::Auto => "auto",
        }
    }
}

impl std::fmt::Display for Dir {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[non_exhaustive]
/// Structured node and document metadata (C2-A-030).
pub struct Metadata {
    #[serde(default, skip_serializing_if = "Option::is_none", with = "super::wire")]
    /// Inline title nodes.
    pub title: Option<Children>,
    #[serde(default, skip_serializing_if = "Option::is_none", with = "super::wire")]
    /// Inline subtitle nodes.
    pub subtitle: Option<Children>,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Author names.
    pub authors: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Authored date text.
    pub date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Bibliography entry for the node.
    pub bibliography: Option<BibliographyMetadata>,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Document headers by placement.
    pub headers: Option<Vec<HeaderFooter>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Document footers by placement.
    pub footers: Option<Vec<HeaderFooter>>,
    #[serde(default, skip_serializing_if = "Option::is_none", with = "super::wire")]
    /// Abstract block nodes.
    pub r#abstract: Option<Children>,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Keyword strings.
    pub keywords: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Custom fields with recursive typed values.
    pub fields: Option<BTreeMap<String, MetadataValue>>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[non_exhaustive]
/// Bibliography fields held in metadata (C2-A-121).
pub struct BibliographyMetadata {
    #[serde(default, skip_serializing_if = "Option::is_none", with = "super::wire")]
    /// Inline entry title.
    pub title: Option<Children>,
    #[serde(default, skip_serializing_if = "Option::is_none", with = "super::wire")]
    /// Inline container title.
    pub container_title: Option<Children>,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Author names.
    pub authors: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Issued date text.
    pub issued: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Digital object identifier.
    pub doi: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Entry URL.
    pub url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "lowercase")]
#[non_exhaustive]
/// A recursively typed custom metadata value (C2-A-212).
pub enum MetadataValue {
    /// String value.
    String(String),
    /// Boolean value.
    Boolean(bool),
    /// JSON number, preserving integer and decimal spellings.
    Number(serde_json::Number),
    /// Inline AST nodes.
    Inlines(NestedNodes),
    /// Block AST nodes.
    Blocks(NestedNodes),
    /// Ordered values.
    List(Vec<Self>),
    /// Named values.
    Map(BTreeMap<String, Self>),
}

#[derive(Debug, Clone, Default, PartialEq)]
/// AST children nested in a custom metadata value.
pub struct NestedNodes(pub Children);

impl Serialize for NestedNodes {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.ser(serializer)
    }
}

impl<'de> Deserialize<'de> for NestedNodes {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Children::de(deserializer).map(Self)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
/// Placement of a document header or footer.
pub enum Placement {
    /// Every page unless a more specific placement applies.
    Default,
    /// First page.
    First,
    /// Even pages.
    Even,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[non_exhaustive]
/// A document header or footer with block children.
pub struct HeaderFooter {
    /// Which pages receive this content.
    pub placement: Placement,
    #[serde(with = "super::wire")]
    /// Header or footer blocks.
    pub children: Children,
}

impl HeaderFooter {
    /// A header or footer at `placement`.
    #[must_use]
    pub fn new(placement: Placement, children: Children) -> Self {
        Self { placement, children }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[non_exhaustive]
/// A citation locator and its inline text (C2-A-120).
pub struct CitationLocator {
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Optional locator label.
    pub label: Option<String>,
    #[serde(with = "super::wire")]
    /// Inline locator text.
    pub children: Children,
}

impl CitationLocator {
    /// A locator with inline text and no label.
    #[must_use]
    pub fn new(children: Children) -> Self {
        Self {
            label: None,
            children,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[non_exhaustive]
/// Decoded include options (C2-A-181).
pub struct IncludeOptions {
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Included line range.
    pub lines: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Named region.
    pub region: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Included row range.
    pub rows: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Included column range or column names.
    pub cols: Option<IncludeColumns>,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Heading level shift.
    pub shift: Option<IncludeShift>,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Code inclusion mode.
    pub code: Option<IncludeCode>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
#[non_exhaustive]
/// A column range or selected column names.
pub enum IncludeColumns {
    /// One-based column range.
    Range(String),
    /// Selected column names.
    Names(Vec<String>),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
#[non_exhaustive]
/// A fixed or automatic include heading shift.
pub enum IncludeShift {
    /// Signed heading level shift.
    Level(i64),
    /// Shift chosen from the include host.
    Auto(IncludeAuto),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
/// The `auto` include heading shift.
pub enum IncludeAuto {
    #[serde(rename = "auto")]
    /// Automatic shift.
    Auto,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
#[non_exhaustive]
/// Code inclusion with a syntax name or a plain boolean flag.
pub enum IncludeCode {
    /// Code syntax name.
    Syntax(String),
    /// Boolean `true` flag.
    Enabled(bool),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
/// A completed document resolution stage.
pub enum Stage {
    /// Includes have expanded.
    IncludeExpansion,
    /// References have resolved.
    ReferenceResolution,
    /// Tables have aligned.
    TableAlignment,
}

impl Stage {
    /// The AST JSON spelling.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::IncludeExpansion => "includeExpansion",
            Self::ReferenceResolution => "referenceResolution",
            Self::TableAlignment => "tableAlignment",
        }
    }
}

// Only the schema's three stage names are accepted by this constructor.
#[allow(clippy::panic)]
impl From<&str> for Stage {
    fn from(value: &str) -> Self {
        match value {
            "includeExpansion" => Self::IncludeExpansion,
            "referenceResolution" => Self::ReferenceResolution,
            "tableAlignment" => Self::TableAlignment,
            _ => panic!("unknown document stage: {value}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[non_exhaustive]
/// A resource declared by the document.
pub struct Resource {
    /// Resource identifier.
    pub id: String,
    /// Media type of the resource.
    pub media_type: String,
    /// SHA-256 digest with its `sha256:` prefix.
    pub digest: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Optional resource URL.
    pub href: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Optional byte size.
    pub size: Option<u64>,
}

impl Resource {
    /// A resource with the required fields and no URL or size.
    #[must_use]
    pub fn new(
        id: impl Into<String>,
        media_type: impl Into<String>,
        digest: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            media_type: media_type.into(),
            digest: digest.into(),
            href: None,
            size: None,
        }
    }
}
