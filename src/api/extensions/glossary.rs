//! The glossary bundle of the 0.2 reference.

#![allow(clippy::indexing_slicing)]
use crate::api::extension::EngineTransform;
use crate::api::extension::engine_transform;
use crate::api::extension::places::{InPlace, PlaceRenderer, Places, slot};

use super::apparatus::output_attrs;
use super::apparatus::{self as app, Body};
use super::{Bundle, Claim, Engine, Form, Matcher, declaration};
use crate::api::json_payload::copy_tree;
use crate::api::{
    Channel, DocumentTransform, Element, Error, Extension, Output, RenderContext, Tree,
};
use crate::options::HeadingIds;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use unicode_normalization::UnicodeNormalization;

const TERM: &str = "carve.term";
const GLOSSARY: &str = "carve.glossary";

fn term_key(text: &str) -> String {
    text.nfc()
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn term_slug(text: &str) -> String {
    crate::resolve::slug::slug(text, HeadingIds::KeepCase)
}

fn claim_term(claim: &Claim<'_>) -> Option<Value> {
    (claim.form == Form::Inline).then(|| {
        let content = app::children(claim.json);
        let mut node = json!({"type":"inline_extension", "name":TERM, "version":"1",
            "children":[], "fallback":app::core_nodes(content)});
        if !content.is_empty() {
            node["slots"] = json!({"text":content});
        }
        node
    })
}

struct Transform;

/// The entries of every glossary in document order.
struct Entries {
    /// The id each term key links to.
    targets: HashMap<String, String>,
    /// For each glossary, the generated id of each term of its lists. A term is known by its
    /// place in the walk: a tree can lack positions, and two files can share an offset.
    ids: Vec<Vec<Option<String>>>,
    taken: HashSet<String>,
    slugs: HashSet<String>,
}

impl Entries {
    fn collect(doc: &mut Value) -> Self {
        let mut entries = Self {
            targets: HashMap::new(),
            ids: Vec::new(),
            taken: app::view_ids(doc),
            slugs: HashSet::new(),
        };
        app::walk(doc, &mut |node| {
            if is_glossary(node) {
                let terms = app::children(node)
                    .iter()
                    .filter(|part| app::ty(part) == "definition_list")
                    .flat_map(app::children)
                    .filter(|part| app::ty(part) == "definition_term");
                let ids = terms.map(|term| entries.add(term)).collect();
                entries.ids.push(ids);
            }
            true
        });
        entries
    }

    /// The first term of a slug takes the id, and the first of a key is the target.
    fn add(&mut self, term: &Value) -> Option<String> {
        let text = app::plain(app::children(term));
        let slug = term_slug(&text);
        let authored = term.pointer("/attrs/id").and_then(Value::as_str);
        let first = self.slugs.insert(slug.clone());
        let generated = (first && authored.is_none())
            .then(|| app::fresh_id(&format!("gloss-{slug}"), &mut self.taken));
        if let Some(id) = authored.or(generated.as_deref()) {
            self.targets
                .entry(term_key(&text))
                .or_insert_with(|| id.to_string());
        }
        generated
    }
}

fn is_glossary(node: &Value) -> bool {
    app::ty(node) == "directive" && node.get("kind").and_then(Value::as_str) == Some("glossary")
}

/// The glossaries that the collecting walk meets in `node`, itself included. A claim of it leaves
/// the inner ones in place. The holder makes the walk enter every field of `node`.
fn glossaries_in(node: &mut Value) -> usize {
    let mut holder = json!({});
    holder["children"] = node.take();
    let mut count = 0;
    app::walk(&mut holder, &mut |inner| {
        count += usize::from(is_glossary(inner));
        true
    });
    *node = holder["children"].take();
    count
}

fn place_glossary(node: &mut Value, ids: &[Option<String>]) {
    let mut body = copy_tree(node);
    let mut ids = ids.iter();
    let lists = body.get_mut("children").and_then(Value::as_array_mut);
    for list in lists
        .into_iter()
        .flatten()
        .filter(|part| app::ty(part) == "definition_list")
    {
        add_glossary_class(list);
        let terms = list.get_mut("children").and_then(Value::as_array_mut);
        for term in terms
            .into_iter()
            .flatten()
            .filter(|part| app::ty(part) == "definition_term")
        {
            if let Some(Some(id)) = ids.next() {
                term["attrs"]["id"] = Value::from(id.as_str());
            }
        }
    }
    *node = app::claim_directive(GLOSSARY, node, body);
}

fn add_glossary_class(list: &mut Value) {
    let mut classes = list
        .pointer("/attrs/classes")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    classes.insert(0, "glossary".into());
    list["attrs"]["classes"] = classes.into();
}

impl DocumentTransform for Transform {
    fn transform(&self, view: Tree) -> Result<Tree, Error> {
        let mut doc = app::view(&view)?;
        let Entries { targets, ids, .. } = Entries::collect(&mut doc);
        app::walk(&mut doc, &mut |node| {
            if app::ty(node) == "inline_extension"
                && node.get("name").and_then(Value::as_str) == Some(TERM)
            {
                let text = app::plain(
                    node.pointer("/slots/text")
                        .and_then(Value::as_array)
                        .map_or(&[], Vec::as_slice),
                );
                if let Some(id) = targets.get(&term_key(&text)) {
                    node["props"] = json!({"href":format!("#{id}")});
                }
            }
            true
        });
        let mut next = 0;
        app::walk(&mut doc, &mut |node| {
            if !is_glossary(node) {
                return true;
            }
            let met = glossaries_in(node);
            place_glossary(node, ids.get(next).map_or(&[], Vec::as_slice));
            next += met;
            false
        });
        if next > 0 {
            super::super::standard::declare_names(&mut doc, &[(GLOSSARY, json!(["body"]))]);
        }
        app::finish(&view, doc)
    }
}

impl EngineTransform for Transform {}

struct Term;
impl PlaceRenderer for Term {
    fn render<'n, 'a>(
        &self,
        node: &'n crate::ast::Node<'a>,
        origin: &crate::html::NodeOrigin<'_, '_>,
        places: &Places<'n, 'a>,
        cx: &RenderContext<'_>,
    ) -> Result<Output, Error> {
        let crate::ast::Node::InlineExtension(extension) = node else {
            return Err(Error::option("renderer", "term needs an inline extension"));
        };
        let href = extension
            .props
            .and_then(|props| props.get("href"))
            .and_then(Value::as_str);
        let mut element = if let Some(href) = href {
            Element::new("a").with_attribute("href", href)
        } else {
            Element::new("span")
        };
        // Only the link of a claimed term writes a destination of its own.
        let own: &[&str] = if href.is_some() { &["href"] } else { &[] };
        element = element.with_attributes(output_attrs(&origin.shell(node), cx, &["term"], own));
        let content = slot(node, "text").unwrap_or_default();
        Ok(element.with_child(places.inlines(content)).into())
    }
}

fn term_extension() -> Extension {
    Extension {
        trusted_raw: false,
        declaration: declaration(TERM, &["text"]),
        renderers: vec![
            (Channel::Interactive, Box::new(InPlace(Term))),
            (Channel::BuildTime, Box::new(InPlace(Term))),
        ],
        transform: None,
    }
}

fn term_matcher() -> Matcher {
    Matcher {
        extension: TERM.into(),
        form: Form::Inline,
        name: "term".into(),
        claimer: super::ClaimerSlot::Engine(Engine(claim_term)),
    }
}

/// `carve.term` alone: the term without the glossary or its transform (C2-X-072).
#[must_use]
pub(crate) fn glossary_term() -> Bundle {
    Bundle {
        extensions: vec![term_extension()],
        matchers: vec![term_matcher()],
        host: super::HostFields::default(),
    }
}

/// The options of [`glossary`]; it takes none yet.
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct GlossaryOptions {}

/// Claims term uses, resolves the document's definition entries and places the glossary.
#[must_use]
pub fn glossary(_options: GlossaryOptions) -> Bundle {
    Bundle {
        extensions: vec![
            term_extension(),
            Extension {
                trusted_raw: false,
                declaration: declaration(GLOSSARY, &["body"]),
                renderers: vec![
                    (Channel::Interactive, Box::new(InPlace(Body))),
                    (Channel::BuildTime, Box::new(InPlace(Body))),
                ],
                transform: Some(engine_transform(Box::new(Transform))),
            },
        ],
        matchers: vec![term_matcher()],
        host: super::HostFields::default(),
    }
}
