//! The glossary bundle of the 0.2 reference.

#![allow(clippy::indexing_slicing)]
use crate::api::extension::ArenaRenderer;
use crate::api::extension::EngineTransform;
use crate::api::extension::engine_transform;

use super::apparatus::output_attrs;
use super::apparatus::{self as app, Body};
use super::{Bundle, Claim, Engine, Form, Matcher, declaration};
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
fn collect_targets(doc: &mut Value) -> (HashMap<String, String>, HashMap<u64, String>) {
    let mut taken = app::view_ids(doc);
    let mut slugs = HashSet::new();
    let mut targets = HashMap::new();
    let mut ids = HashMap::new();
    app::walk(doc, &mut |node| {
        if app::ty(node) == "directive"
            && node.get("kind").and_then(Value::as_str) == Some("glossary")
        {
            for list in app::children(node)
                .iter()
                .filter(|part| app::ty(part) == "definition_list")
            {
                for term in app::children(list)
                    .iter()
                    .filter(|part| app::ty(part) == "definition_term")
                {
                    let text = app::plain(app::children(term));
                    let slug = term_slug(&text);
                    let authored = term.pointer("/attrs/id").and_then(Value::as_str);
                    let id = if slugs.insert(slug.clone()) && authored.is_none() {
                        let id = app::fresh_id(&format!("gloss-{slug}"), &mut taken);
                        if let Some(at) = term.pointer("/pos/startOffset").and_then(Value::as_u64) {
                            ids.insert(at, id.clone());
                        }
                        Some(id)
                    } else {
                        authored.map(str::to_string)
                    };
                    if let Some(id) = id {
                        targets.entry(term_key(&text)).or_insert(id);
                    }
                }
            }
        }
        true
    });
    (targets, ids)
}

fn place_glossary(node: &mut Value, ids: &HashMap<u64, String>) -> bool {
    if app::ty(node) != "directive" || node.get("kind").and_then(Value::as_str) != Some("glossary")
    {
        return false;
    }
    let mut body = node.clone();
    if let Some(parts) = body.get_mut("children").and_then(Value::as_array_mut) {
        for list in parts
            .iter_mut()
            .filter(|part| app::ty(part) == "definition_list")
        {
            let attrs = list
                .as_object_mut()
                .map(|map| map.entry("attrs").or_insert_with(|| json!({})));
            if let Some(attrs) = attrs {
                let mut classes = attrs
                    .get("classes")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                classes.insert(0, Value::from("glossary"));
                attrs["classes"] = Value::Array(classes);
            }
            if let Some(terms) = list.get_mut("children").and_then(Value::as_array_mut) {
                for term in terms {
                    if let Some(at) = term.pointer("/pos/startOffset").and_then(Value::as_u64)
                        && let Some(id) = ids.get(&at)
                    {
                        term["attrs"]["id"] = Value::from(id.clone());
                    }
                }
            }
        }
    }
    *node = app::claim_directive(GLOSSARY, node, &[body]);
    true
}

impl DocumentTransform for Transform {
    fn transform(&self, view: Tree) -> Result<Tree, Error> {
        let mut doc = app::view(&view)?;
        let (targets, ids) = collect_targets(&mut doc);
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
        let mut claimed = false;
        app::walk(&mut doc, &mut |node| {
            let found = place_glossary(node, &ids);
            claimed |= found;
            !found
        });
        if claimed {
            super::super::standard::declare_names(&mut doc, &[(GLOSSARY, json!(["body"]))]);
        }
        app::finish(&view, doc)
    }
}

impl EngineTransform for Transform {}

struct Term;
impl ArenaRenderer for Term {
    fn render_arena(
        &self,
        node: &crate::ast::Node<'_>,
        origin: &crate::html::NodeOrigin<'_, '_>,
        cx: &RenderContext<'_>,
    ) -> Result<Output, Error> {
        self.render_owned(&origin.node(node), cx)
    }

    fn render_owned(
        &self,
        node: &crate::ast::owned::Node,
        cx: &RenderContext<'_>,
    ) -> Result<Output, Error> {
        let crate::ast::owned::Node::InlineExtension(extension) = node else {
            return Err(Error::option("renderer", "term needs an inline extension"));
        };
        let content = extension
            .slot("text")
            .map_or(&[][..], crate::ast::owned::Children::as_slice);
        let href = extension
            .props
            .as_ref()
            .and_then(|props| props.get("href"))
            .and_then(Value::as_str);
        let mut element = if let Some(href) = href {
            Element::new("a").with_attribute("href", href)
        } else {
            Element::new("span")
        };
        element = element.with_attributes(output_attrs(node, cx, &["term"], &["href"]));
        Ok(element.with_child(cx.inlines(content)).into())
    }
}

fn term_extension() -> Extension {
    Extension {
        trusted_raw: false,
        declaration: declaration(TERM, &["text"]),
        renderers: vec![
            (Channel::Interactive, Box::new(Term)),
            (Channel::BuildTime, Box::new(Term)),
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
                    (Channel::Interactive, Box::new(Body)),
                    (Channel::BuildTime, Box::new(Body)),
                ],
                transform: Some(engine_transform(Box::new(Transform))),
            },
        ],
        matchers: vec![term_matcher()],
        host: super::HostFields::default(),
    }
}
