//! Typed capabilities of the options at the JSON boundary.

use serde::Deserialize;
use std::collections::HashMap;
use std::sync::OnceLock;

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum WriterKey {
    Includes,
    Extensions,
    Renderers,
    AlignTables,
    HeadingShift,
    Social,
    Roundtrip,
    SmartTypography,
    StrictLosses,
    UrlPolicy,
    Profile,
    MaxLosses,
    #[serde(other)]
    Other,
}

#[derive(Clone, Copy, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub(super) enum Stage {
    Parse,
    Resolve,
    Render,
    ExportMarkdown,
    Format,
    Import,
    Lint,
    Tree,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Readers {
    One(Stage),
    Many(Vec<Stage>),
}

#[derive(Deserialize)]
struct Catalog {
    options: Vec<Row>,
}

#[derive(Deserialize)]
struct Row {
    name: String,
    read_by: Readers,
    maximum: Option<u64>,
}

pub(super) struct OptionRow {
    pub key: WriterKey,
    readers: Readers,
    pub maximum: Option<u64>,
}

impl OptionRow {
    pub fn read_by(&self, stages: &[Stage]) -> bool {
        match &self.readers {
            Readers::One(stage) => stages.contains(stage),
            Readers::Many(list) => list.iter().any(|stage| stages.contains(stage)),
        }
    }
}

pub(super) fn lookup(name: &str) -> Option<&'static OptionRow> {
    static ROWS: OnceLock<HashMap<String, OptionRow>> = OnceLock::new();
    ROWS.get_or_init(|| {
        let data = include_str!("../../../spec-data/options.json");
        let Ok(catalog) = serde_json::from_str::<Catalog>(data) else {
            return HashMap::new();
        };
        catalog
            .options
            .into_iter()
            .map(|row| {
                let input =
                    serde::de::value::StrDeserializer::<serde::de::value::Error>::new(&row.name);
                let key = WriterKey::deserialize(input).unwrap_or(WriterKey::Other);
                (
                    row.name,
                    OptionRow {
                        key,
                        readers: row.read_by,
                        maximum: row.maximum,
                    },
                )
            })
            .collect()
    })
    .get(name)
}
