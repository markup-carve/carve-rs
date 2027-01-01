//! The index bundle of the 0.2 reference.

#![allow(clippy::indexing_slicing)]
use crate::api::extension::ArenaRenderer;
use crate::api::extension::EngineTransform;
use crate::api::extension::engine_transform;
use crate::api::extension::places::InPlace;

use super::apparatus::{self as app, Body};
use super::index_cost::{IndexCost, IndexFiles};
use super::index_headings::IndexHeadings;
use super::{Bundle, Claim, Engine, Form, Matcher, declaration};
use crate::api::json_payload::copy_tree;
use crate::api::{
    Channel, DocumentTransform, Element, Error, Extension, Output, RenderContext, RenderOptions,
    Tree,
};
use crate::options::HeadingIds;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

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
    /// What `display` writes beside its text, for each file whose definitions an index resolved it with.
    costs: BTreeMap<usize, usize>,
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

fn index_list(
    entries: &mut BTreeMap<String, Entry>,
    cost: &IndexCost<'_>,
    label: &str,
    budget: &mut i64,
) -> Option<Value> {
    if *budget < 0 {
        return None;
    }
    let mut items = Vec::new();
    for entry in entries.values_mut() {
        // Measured only for an entry the budget still reaches: many entries may share one long definition.
        let measured = entry.costs.entry(cost.file());
        let bytes = *measured.or_insert_with(|| cost.of(&entry.display));
        *budget -= i64::try_from(app::plain(&entry.display).len() + bytes + 10).unwrap_or(i64::MAX);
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
        self.transform_for(view, &RenderOptions::default())
    }
}

/// The keys of the footnote marks that the entries show.
fn note_keys(entries: &BTreeMap<String, Entry>) -> BTreeSet<String> {
    let mut keys = BTreeSet::new();
    let displays = entries.values().flat_map(|entry| &entry.display);
    let mut shown = json!({"children": displays.collect::<Vec<_>>()});
    app::walk(&mut shown, &mut |node| {
        if app::ty(node) == "footnote_ref"
            && let Some(key) = node.get("key").and_then(|key| key.as_str())
        {
            keys.insert(key.to_string());
        }
        true
    });
    keys
}

impl EngineTransform for Transform {
    fn transform_for(&self, view: Tree, opts: &RenderOptions) -> Result<Tree, Error> {
        let mut doc = app::view(&view)?;
        let mut taken = app::view_ids(&doc);
        let mut entries: BTreeMap<String, Entry> = BTreeMap::new();
        app::walk(&mut doc, &mut |node| {
            // C2-N-090: a definition renders nothing, so its markers count where a use copies them.
            if matches!(
                app::ty(node),
                "footnote" | "inline_footnote" | "snippet_definition"
            ) {
                return false;
            }
            if app::ty(node) != "inline_extension"
                || node.get("name").is_none_or(|name| name != MARKER)
            {
                return true;
            }
            let term = node
                .pointer("/slots/term")
                .and_then(|term| term.as_array())
                .map_or(&[][..], Vec::as_slice);
            let slug = crate::resolve::slug::slug(&app::plain(term), HeadingIds::Lower);
            // C2-N-092: an entry is a copy of its term, which keeps its ids.
            let entry = entries.entry(slug.clone()).or_insert_with(|| Entry {
                display: app::without_ids(app::core_nodes(term)),
                costs: BTreeMap::new(),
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
        let src_bytes = view.document().src_byte_length.unwrap_or(0);
        let mut budget = 1_000_000_i64.max(src_bytes.saturating_mul(8));
        let files = IndexFiles::read(&mut doc);
        let keys = files.open_keys(entries.values().flat_map(|entry| &entry.display));
        let headings = IndexHeadings::read(&view, &mut doc, keys, note_keys(&entries))?;
        let mut indexes = files.indexes();
        let mut claimed = false;
        app::walk(&mut doc, &mut |node| {
            if app::ty(node) != "directive" || node.get("kind").is_none_or(|kind| kind != "index") {
                return true;
            }
            let cost = IndexCost::new(&files, &headings, indexes.next().unwrap_or_default(), opts);
            let Some(list) = index_list(&mut entries, &cost, &self.backref_label, &mut budget)
            else {
                return false;
            };
            let mut body = copy_tree(node);
            if let Some(parts) = body
                .get_mut("children")
                .and_then(|parts| parts.as_array_mut())
            {
                parts.push(list);
            }
            *node = app::claim_directive(INDEX, node, body);
            claimed = true;
            false
        });
        if claimed {
            super::super::standard::declare_names(&mut doc, &[(INDEX, json!(["body"]))]);
        }
        app::finish(&view, doc)
    }
}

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
            .and_then(|id| id.as_str());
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
