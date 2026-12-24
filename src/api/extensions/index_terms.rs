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
use crate::html::attrs::{El, Filter, Val};
use crate::html::esc;
use crate::html::url::filter_value;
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
    attribute_bytes: Option<usize>,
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

/// What a link definition adds to the element of each reference that resolves through it (C2-I-085).
#[derive(Deserialize)]
struct Definition {
    key: String,
    lang: Option<String>,
    #[serde(default)]
    attrs: DefinitionAttrs,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct DefinitionAttrs {
    id: Option<String>,
    classes: Vec<String>,
    key_values: Vec<(String, String)>,
}

/// The first link definition of each key.
#[derive(Default)]
struct Definitions(BTreeMap<String, Definition>);

impl Definitions {
    fn add(&mut self, definition: Definition) {
        self.0.entry(definition.key.clone()).or_insert(definition);
    }

    fn of(&self, node: &Shown<'_>) -> Option<&Definition> {
        let reference = matches!(node.kind, "link" | "image") && node.href.is_some();
        self.0.get(node.key.filter(|_| reference)?)
    }

    /// What the HTML writer adds for the attributes, languages and destinations of an entry to each index.
    fn attribute_bytes(&self, entry: &Entry) -> usize {
        let mut bytes = 0;
        let mut pending: Vec<_> = entry.display.iter().map(|value| (value, false)).collect();
        while let Some((value, in_link)) = pending.pop() {
            let mut below = in_link;
            if let Ok(node) = Shown::deserialize(value) {
                // C2-H-081: a link inside link text writes no element. An unresolved reference is written there too.
                if !in_link || !node.is_anchor() {
                    bytes += node.written_bytes(self.of(&node));
                }
                below |= node.kind == "link" && node.href.is_some();
            }
            pending.extend(value.as_array().into_iter().flatten().map(|v| (v, below)));
            for (key, field) in value.as_object().into_iter().flatten() {
                if key != "attrs" {
                    pending.push((field, below));
                }
            }
        }
        bytes
    }
}

/// The fields of a node in `display` that its element writes.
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
    key: Option<&'a str>,
    #[serde(rename = "refForm")]
    ref_form: Option<&'a str>,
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
    /// The bytes of the attributes as the HTML writer writes them, or of the source of an unresolved reference.
    fn written_bytes(&self, definition: Option<&Definition>) -> usize {
        if self.is_unresolved() {
            return self.literal_bytes();
        }
        let mut classes = self.attrs.classes.clone();
        let mut key_values = self.attrs.key_values.clone();
        if let Some(definition) = definition {
            classes.extend(definition.attrs.classes.iter().map(String::as_str));
            let own = |key: &str| {
                let mut pairs = self.attrs.key_values.iter();
                pairs.any(|(k, _)| k.eq_ignore_ascii_case(key))
            };
            let added = definition.attrs.key_values.iter();
            key_values.extend(
                added
                    .filter(|(k, _)| !own(k))
                    .map(|(k, v)| (k.as_str(), v.as_str())),
            );
        }
        let attrs = crate::ast::Attrs {
            // A copy of the term drops its own id, never that of the definition.
            id: definition.and_then(|d| d.attrs.id.as_deref()),
            classes: &classes,
            key_values: &key_values,
        };
        // C2-H-141: a `lang` key of the reference replaces the definition's language too.
        let mut own = self.attrs.key_values.iter();
        let keyed = own.any(|(key, _)| key.eq_ignore_ascii_case("lang"));
        let given = definition.filter(|_| !keyed);
        let lang = self.lang.or_else(|| given.and_then(|d| d.lang.as_deref()));
        let mut el = El::new(Some(&attrs), lang).with_dir(self.dir);
        el.structural = self.own_attributes();
        if self.kind == "image" && self.href.is_some() {
            // The text of the entry counts the alternative text.
            el.skip_keys = &["alt"];
        }
        if self.kind == "span" {
            // The empty key only names an element.
            el.skip_semantic_keys = &[("kbd", None)];
        }
        let filter = Filter {
            policy: None,
            id_prefix: "",
        };
        el.write(filter).len()
    }

    /// The attributes the node writes from its own fields, which win over an authored pair (C2-H-013).
    fn own_attributes(&self) -> Vec<(&'static str, Val<'_>)> {
        let name = match self.kind {
            "link" | "autolink" | "xref" => "href",
            "image" => "src",
            _ => return Vec::new(),
        };
        let Some(destination) = self.href else {
            return Vec::new();
        };
        // C2-H-082: a denied destination is written empty.
        let mut own = vec![(name, Some(filter_value(name, destination).into()))];
        if let Some(tooltip) = self.tooltip {
            own.push(("title", Some(tooltip.into())));
        }
        own
    }

    fn is_anchor(&self) -> bool {
        self.href.is_some() && matches!(self.kind, "link" | "autolink" | "xref")
    }

    /// Whether the node is a reference without a target.
    fn is_unresolved(&self) -> bool {
        self.href.is_none() && matches!(self.kind, "link" | "image" | "xref")
    }

    /// C2-H-085, C2-H-086: an unresolved reference writes its attribute block as text, and its key unless it is
    /// collapsed.
    fn literal_bytes(&self) -> usize {
        let text = |value: &str| {
            let mut out = String::new();
            esc::text(value, &mut out);
            out.len()
        };
        let classes: usize = self.attrs.classes.iter().map(|class| text(class) + 2).sum();
        let pairs = self.attrs.key_values.iter();
        let pairs: usize = pairs.map(|(key, value)| key.len() + text(value) + 4).sum();
        let full = self.kind == "xref" || self.ref_form == Some("full");
        let key = self.key.filter(|_| full).map_or(0, text);
        self.lang.map_or(0, str::len) + 4 + classes + pairs + key
    }
}

fn index_list(
    entries: &mut BTreeMap<String, Entry>,
    definitions: &Definitions,
    label: &str,
    budget: &mut i64,
) -> Option<Value> {
    let mut items = Vec::new();
    for entry in entries.values_mut() {
        // Measured only for an entry the budget still reaches: many entries may share one long definition.
        let measured = entry.attribute_bytes;
        let attribute_bytes = measured.unwrap_or_else(|| definitions.attribute_bytes(entry));
        entry.attribute_bytes = Some(attribute_bytes);
        *budget -= i64::try_from(app::plain(&entry.display).len() + attribute_bytes + 10)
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
        let mut definitions = Definitions::default();
        app::walk(&mut doc, &mut |node| {
            if matches!(app::ty(node), "footnote" | "inline_footnote") {
                return false;
            }
            if app::ty(node) == "link_reference_definition"
                && let Ok(definition) = Definition::deserialize(&*node)
            {
                definitions.add(definition);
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
            let entry = entries.entry(slug.clone()).or_insert_with(|| Entry {
                display: app::without_ids(app::core_nodes(term)),
                attribute_bytes: None,
                ids: Vec::new(),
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
            let Some(list) =
                index_list(&mut entries, &definitions, &self.backref_label, &mut budget)
            else {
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
