//! The index bundle of the 0.2 reference.

#![allow(clippy::indexing_slicing)]
use crate::api::extension::ArenaRenderer;
use crate::api::extension::EngineTransform;
use crate::api::extension::engine_transform;
use crate::api::extension::places::InPlace;

use super::apparatus::{self as app, Body};
use super::{Bundle, Claim, Engine, Form, Matcher, declaration};
use crate::api::{
    Channel, DocumentTransform, Element, Error, Extension, Output, RenderContext, Tree,
};
use crate::html::attrs::{El, Filter};
use crate::options::HeadingIds;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

const MARKER: &str = "carve.indexTerm";
const INDEX: &str = "carve.index";

/// The label at the start of an index back-link's accessible name.
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct IndexOptions {
    /// The label of each back reference.
    pub backref_label: Option<String>,
}

fn claim_marker(claim: &Claim<'_>) -> Option<Value> {
    (claim.form == Form::Inline).then(|| {
        let content = app::children(claim.json);
        let mut node = json!({"type":"inline_extension", "name":MARKER, "version":"1",
            "children":[], "fallback":[]});
        if !content.is_empty() {
            node["slots"] = json!({"term":content});
        }
        node
    })
}

struct Entry {
    display: Vec<Value>,
    /// What the attributes of `display` add to each index that shows it.
    attribute_bytes: usize,
    ids: Vec<String>,
}
struct Transform {
    backref_label: String,
}

fn index_line(entry: &Entry, label: &str, budget: &mut i64) -> Vec<Value> {
    let term = app::written(&entry.display);
    let name = format!("{label} {term}");
    let mut line = entry.display.clone();
    line.push(json!({"type":"text", "value":" "}));
    for (at, id) in entry.ids.iter().enumerate() {
        *budget -= i64::try_from(id.len() + name.len() + 80).unwrap_or(i64::MAX);
        if *budget < 0 {
            break;
        }
        if at > 0 {
            line.push(json!({"type":"text", "value":" "}));
        }
        let total = entry.ids.len();
        let mut children = vec![json!({"type":"text", "value":"↩"})];
        if total > 1 {
            children.push(json!({"type":"superscript", "children":[{"type":"text", "value":(at + 1).to_string()}]}));
        }
        let accessible = if total == 1 {
            name.clone()
        } else {
            format!("{name} {}", at + 1)
        };
        line.push(
            json!({"type":"link", "href":format!("#{id}"), "children":children,
            "attrs":{"classes":["index-backref"], "keyValues":[["aria-label",accessible]]}}),
        );
    }
    line
}

impl Entry {
    /// Counts what the HTML writer adds for the attributes and languages in `display` to each index.
    fn with_attribute_bytes(mut self) -> Self {
        let mut pending: Vec<_> = self.display.iter().collect();
        while let Some(value) = pending.pop() {
            pending.extend(value.as_array().into_iter().flatten());
            for (key, field) in value.as_object().into_iter().flatten() {
                if key != "attrs" {
                    pending.push(field);
                }
            }
            if let Ok(node) = Shown::deserialize(value) {
                self.attribute_bytes += node.written_attributes();
            }
        }
        self
    }
}

/// The fields of a node in `display` that its element writes as attributes.
#[derive(Deserialize)]
struct Shown<'a> {
    #[serde(rename = "type")]
    kind: &'a str,
    #[serde(default, borrow)]
    attrs: ShownAttrs<'a>,
    lang: Option<&'a str>,
    dir: Option<&'a str>,
    /// A reference without a target is written as its source, its attribute block included.
    #[serde(alias = "src")]
    href: Option<&'a str>,
    tooltip: Option<&'a str>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct ShownAttrs<'a> {
    #[serde(borrow)]
    classes: Vec<&'a str>,
    #[serde(borrow)]
    key_values: Vec<(&'a str, &'a str)>,
}

impl Shown<'_> {
    /// The bytes of the authored attributes and the language as the HTML writer writes them.
    fn written_attributes(&self) -> usize {
        let attrs = crate::ast::Attrs {
            id: None,
            classes: &self.attrs.classes,
            key_values: &self.attrs.key_values,
        };
        let mut el = El::new(Some(&attrs), self.lang).with_dir(self.dir);
        el.skip_keys = self.own_attributes();
        if self.kind == "span" {
            // The empty key only names an element.
            el.skip_semantic_keys = &[("kbd", None)];
        }
        el.write(Filter {
            policy: None,
            id_prefix: "",
        })
        .len()
    }

    /// The attributes the node writes from its own fields, which win over an authored pair (C2-H-013).
    fn own_attributes(&self) -> &'static [&'static str] {
        match (self.kind, self.tooltip) {
            _ if self.href.is_none() => &[],
            ("link", None) => &["href"],
            ("link", Some(_)) => &["href", "title"],
            ("image", None) => &["src", "alt"],
            ("image", Some(_)) => &["src", "alt", "title"],
            _ => &[],
        }
    }
}

fn index_list(entries: &BTreeMap<String, Entry>, label: &str, budget: &mut i64) -> Option<Value> {
    let mut items = Vec::new();
    for entry in entries.values() {
        *budget -= i64::try_from(app::plain(&entry.display).len() + entry.attribute_bytes + 10)
            .unwrap_or(i64::MAX);
        if *budget < 0 {
            break;
        }
        items.push(json!({"type":"list_item", "children":[{"type":"paragraph",
            "children":index_line(entry, label, budget)}]}));
        if *budget < 0 {
            break;
        }
    }
    (!items.is_empty()).then(|| {
        json!({"type":"list", "marker":{"kind":"bullet", "char":"-"},
        "spacing":"tight", "attrs":{"classes":["index"]}, "children":items})
    })
}

impl DocumentTransform for Transform {
    fn transform(&self, view: Tree) -> Result<Tree, Error> {
        let mut doc = app::view(&view)?;
        let mut taken = app::view_ids(&doc);
        let mut entries: BTreeMap<String, Entry> = BTreeMap::new();
        app::walk(&mut doc, &mut |node| {
            if matches!(app::ty(node), "footnote" | "inline_footnote") {
                return false;
            }
            if app::ty(node) != "inline_extension"
                || node.get("name").and_then(Value::as_str) != Some(MARKER)
            {
                return true;
            }
            let term = node
                .pointer("/slots/term")
                .and_then(Value::as_array)
                .map_or(&[][..], Vec::as_slice);
            let slug = crate::resolve::slug::slug(&app::plain(term), HeadingIds::Lower);
            // C2-N-092: an entry is a copy of its term, which keeps its ids.
            let entry = entries.entry(slug.clone()).or_insert_with(|| {
                Entry {
                    display: app::without_ids(app::core_nodes(term)),
                    attribute_bytes: 0,
                    ids: Vec::new(),
                }
                .with_attribute_bytes()
            });
            let id = app::fresh_id(&format!("idx-{slug}-{}", entry.ids.len() + 1), &mut taken);
            entry.ids.push(id.clone());
            node["props"] = json!({"id":id});
            false
        });
        if entries.is_empty() {
            return app::finish(&view, doc);
        }
        let src_bytes = doc
            .get("srcByteLength")
            .and_then(Value::as_i64)
            .unwrap_or(0);
        let mut budget = 1_000_000_i64.max(8 * src_bytes);
        let mut claimed = false;
        app::walk(&mut doc, &mut |node| {
            if app::ty(node) != "directive"
                || node.get("kind").and_then(Value::as_str) != Some("index")
            {
                return true;
            }
            let Some(list) = index_list(&entries, &self.backref_label, &mut budget) else {
                return false;
            };
            let mut body = node.clone();
            if let Some(parts) = body.get_mut("children").and_then(Value::as_array_mut) {
                parts.push(list);
            }
            *node = app::claim_directive(INDEX, node, &[body]);
            claimed = true;
            false
        });
        if claimed {
            super::super::standard::declare_names(&mut doc, &[(INDEX, json!(["body"]))]);
        }
        app::finish(&view, doc)
    }
}

impl EngineTransform for Transform {}

struct Marker;
impl ArenaRenderer for Marker {
    fn render_owned(
        &self,
        node: &crate::ast::owned::Node,
        _cx: &RenderContext<'_>,
    ) -> Result<Output, Error> {
        let crate::ast::owned::Node::InlineExtension(extension) = node else {
            return Err(Error::option(
                "renderer",
                "index term needs an inline extension",
            ));
        };
        let id = extension
            .props
            .as_ref()
            .and_then(|props| props.get("id"))
            .and_then(Value::as_str);
        let mut element = Element::new("span");
        if let Some(id) = id {
            element = element.with_attribute("id", id);
        }
        Ok(element.with_attribute("class", "index-term").into())
    }
}

fn marker_extension() -> Extension {
    Extension {
        trusted_raw: false,
        declaration: declaration(MARKER, &["term"]),
        renderers: vec![
            (Channel::Interactive, Box::new(Marker)),
            (Channel::BuildTime, Box::new(Marker)),
        ],
        transform: None,
    }
}

fn marker_matcher() -> Matcher {
    Matcher {
        extension: MARKER.into(),
        form: Form::Inline,
        name: "index".into(),
        claimer: super::ClaimerSlot::Engine(Engine(claim_marker)),
    }
}

/// `carve.indexTerm` alone: the marker without the index or its transform (C2-X-072).
#[must_use]
pub(crate) fn index_marker() -> Bundle {
    Bundle {
        extensions: vec![marker_extension()],
        matchers: vec![marker_matcher()],
        host: super::HostFields::default(),
    }
}

/// Invisible index markers and a sorted list with a back-link per use.
#[must_use]
pub fn index(options: IndexOptions) -> Bundle {
    let label = options.backref_label.unwrap_or_else(|| "Back to".into());
    Bundle {
        extensions: vec![
            marker_extension(),
            Extension {
                trusted_raw: false,
                declaration: declaration(INDEX, &["body"]),
                renderers: vec![
                    (Channel::Interactive, Box::new(InPlace(Body))),
                    (Channel::BuildTime, Box::new(InPlace(Body))),
                ],
                transform: Some(engine_transform(Box::new(Transform {
                    backref_label: label,
                }))),
            },
        ],
        matchers: vec![marker_matcher()],
        host: super::HostFields::default(),
    }
}
