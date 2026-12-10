//! Schema-defined values nested in public owned AST nodes.

use super::{Children, Wire, WireSer};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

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
            if fields.contains_key("type") {
                fields.remove("origin");
            }
            for child in fields.values_mut() {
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

pub(crate) fn with_typed_json_mut<T, F>(value: &mut T, f: F)
where
    T: serde::Serialize + serde::de::DeserializeOwned,
    F: FnOnce(&mut serde_json::Value),
{
    let mut json = serde_json::to_value(&*value).expect("AST field serializes");
    f(&mut json);
    *value = serde_json::from_value(json).expect("AST field stays schema-valid");
}


#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Dir {
    Ltr,
    Rtl,
    Auto,
}

impl Dir {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ltr => "ltr",
            Self::Rtl => "rtl",
            Self::Auto => "auto",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Metadata {
    #[serde(default, skip_serializing_if = "Option::is_none", with = "super::wire")]
    pub title: Option<Children>,
    #[serde(default, skip_serializing_if = "Option::is_none", with = "super::wire")]
    pub subtitle: Option<Children>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub authors: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bibliography: Option<BibliographyMetadata>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub headers: Option<Vec<HeaderFooter>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub footers: Option<Vec<HeaderFooter>>,
    #[serde(default, skip_serializing_if = "Option::is_none", with = "super::wire")]
    pub r#abstract: Option<Children>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keywords: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fields: Option<BTreeMap<String, MetadataValue>>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BibliographyMetadata {
    #[serde(default, skip_serializing_if = "Option::is_none", with = "super::wire")]
    pub title: Option<Children>,
    #[serde(default, skip_serializing_if = "Option::is_none", with = "super::wire")]
    pub container_title: Option<Children>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub authors: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub issued: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub doi: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "lowercase")]
pub enum MetadataValue {
    String(String),
    Boolean(bool),
    Number(serde_json::Number),
    Inlines(NestedNodes),
    Blocks(NestedNodes),
    List(Vec<Self>),
    Map(BTreeMap<String, Self>),
}

#[derive(Debug, Clone, Default, PartialEq)]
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
pub enum Placement {
    Default,
    First,
    Even,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HeaderFooter {
    pub placement: Placement,
    #[serde(with = "super::wire")]
    pub children: Children,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CitationLocator {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(with = "super::wire")]
    pub children: Children,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IncludeOptions {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lines: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub region: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rows: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cols: Option<IncludeColumns>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shift: Option<IncludeShift>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<IncludeCode>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum IncludeColumns {
    Range(String),
    Names(Vec<String>),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum IncludeShift {
    Level(i64),
    Auto(IncludeAuto),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum IncludeAuto {
    #[serde(rename = "auto")]
    Auto,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum IncludeCode {
    Syntax(String),
    Enabled(bool),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Stage {
    IncludeExpansion,
    ReferenceResolution,
    TableAlignment,
}

impl Stage {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::IncludeExpansion => "includeExpansion",
            Self::ReferenceResolution => "referenceResolution",
            Self::TableAlignment => "tableAlignment",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Resource {
    pub id: String,
    pub media_type: String,
    pub digest: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub href: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
}
