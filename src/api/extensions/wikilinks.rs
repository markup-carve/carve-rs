//! `wikilinks` (carve-js#5070): the standard `:wiki` matcher (C2-X-057)
//! with a link renderer.

use super::apparatus::output_attrs;
use super::{Bundle, Claim, Engine, Form, Matcher, declaration};
use crate::api::deep_view::{is_away, on_caller};
use crate::api::extension::ArenaRenderer;
use crate::api::extension::places::{InPlace, PlaceRenderer, Places, fallback, node_fallback};
use crate::api::{Attribute, Channel, Element, Error, Extension, Output, RenderContext};
use serde_json::{Value, json};
use std::sync::Arc;

/// What a [`UrlGenerator`] is called with.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct WikilinkRequest<'a> {
    /// The page name, without its anchor.
    pub page: &'a str,
}

/// Maps a wiki page name to a URL; the anchor is appended afterwards.
/// `None` keeps the default slug.
#[derive(Clone)]
pub struct UrlGenerator(Arc<UrlFn>);

/// The host function of a [`UrlGenerator`].
pub type UrlFn = dyn Fn(&WikilinkRequest<'_>) -> Option<String> + Send + Sync;

impl UrlGenerator {
    /// The generator of a host function.
    pub fn new(
        call: impl Fn(&WikilinkRequest<'_>) -> Option<String> + Send + Sync + 'static,
    ) -> Self {
        Self(Arc::new(call))
    }

    pub(crate) fn call(&self, request: &WikilinkRequest<'_>) -> Option<String> {
        if is_away() {
            let (call, page) = (Arc::clone(&self.0), request.page.to_string());
            return on_caller(move || call(&WikilinkRequest { page: &page }));
        }
        (self.0)(request)
    }
}

impl std::fmt::Debug for UrlGenerator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("UrlGenerator(..)")
    }
}

/// The options of [`wikilinks`].
#[derive(Clone, Default)]
#[non_exhaustive]
pub struct WikilinksOptions {
    /// Default: a lowercase hyphen slug.
    pub url_generator: Option<UrlGenerator>,
    /// The classes of the link, space separated; default `wikilink`.
    pub css_class: Option<String>,
    /// Opens links in a new tab (`target="_blank" rel="noopener"`).
    pub new_window: bool,
}

fn slug(page: &str) -> String {
    let lower = page.trim().to_lowercase();
    let mut out = String::new();
    let mut space = false;
    for c in lower.chars() {
        if c.is_whitespace() {
            space = true;
            continue;
        }
        if space {
            out.push('-');
            space = false;
        }
        if c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_' | '/') {
            out.push(c);
        }
    }
    let mut collapsed = String::new();
    for c in out.chars() {
        if !(c == '-' && collapsed.ends_with('-')) {
            collapsed.push(c);
        }
    }
    collapsed
}

/// `Page#anchor`: the page and the anchor with its `#`, each possibly empty.
fn target(text: &str) -> (String, String) {
    let path = text.split_once('|').map_or(text, |(p, _)| p).trim();
    match path.split_once('#') {
        Some((page, anchor)) => (page.trim().to_string(), format!("#{anchor}")),
        None => (path.to_string(), String::new()),
    }
}

/// C2-X-057: the target before the first `|`, the display text (the
/// fallback) after it; without a `|` both are the whole body.
fn claim(claim: &Claim<'_>) -> Option<Value> {
    if claim.form != Form::Inline {
        return None;
    }
    let children: Vec<Value> = claim
        .json
        .get("children")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let text = super::super::standard::plain_text(&children);
    let (target, display) = text.split_once('|').unwrap_or((&text, &text));
    Some(json!({
        "type": "inline_extension",
        "name": "carve.wiki",
        "version": "1",
        "children": [],
        "props": {"target": target},
        "fallback": [{"type": "text", "value": display}],
    }))
}

struct Link {
    generate: Option<UrlGenerator>,
    classes: Vec<String>,
    new_window: bool,
}

impl PlaceRenderer for Link {
    fn render<'n, 'a>(
        &self,
        node: &'n crate::ast::Node<'a>,
        origin: &crate::html::NodeOrigin<'_, '_>,
        places: &Places<'n, 'a>,
        cx: &RenderContext<'_>,
    ) -> Result<Output, Error> {
        let shell = origin.shell(node);
        let crate::ast::owned::Node::InlineExtension(extension) = &shell else {
            return Err(Error::option(
                "renderer",
                "wiki link needs an inline extension",
            ));
        };
        let display = origin.plain_text(fallback(node));
        let source = extension
            .props
            .as_ref()
            .and_then(|props| props.get("target"))
            .and_then(Value::as_str)
            .unwrap_or(&display);
        let (page, anchor) = target(source);
        let href = self
            .generate
            .as_ref()
            .and_then(|g| g.call(&WikilinkRequest { page: &page }))
            .unwrap_or_else(|| slug(&page))
            + &anchor;
        // C2-X-057: the target becomes a link only through the URL policy (C2-H-159).
        if (page.is_empty() && anchor.is_empty())
            || !crate::html::url::allowed(&href, &cx.options().url_policy)
        {
            return Ok(node_fallback(node, origin, places, cx));
        }
        let base: Vec<_> = self.classes.iter().map(String::as_str).collect();
        let drop = if self.new_window {
            &["href", "data-wikilink", "target", "rel"][..]
        } else {
            &["href", "data-wikilink"][..]
        };
        let mut attrs = output_attrs(&shell, cx, &base, drop);
        // C2-H-009: id and class, then lang and dir, come before every other attribute.
        let rank = |attribute: &Attribute| match attribute.name.as_str() {
            "id" | "class" => 0,
            "lang" | "dir" => 1,
            _ => 2,
        };
        attrs.sort_by_key(rank);
        let at = attrs
            .iter()
            .take_while(|attribute| rank(attribute) < 2)
            .count();
        attrs.insert(at, Attribute::new("data-wikilink", &page));
        if self.new_window {
            attrs.push(Attribute::new("target", "_blank"));
            attrs.push(Attribute::new("rel", "noopener"));
        }
        let barless = extension
            .source
            .as_ref()
            .is_some_and(|source| source.form == Form::Inline && !source.body.contains('|'));
        let shown = if !barless {
            display
        } else if page.is_empty() {
            anchor
        } else {
            page.clone()
        };
        Ok(Element::new("a")
            .with_attribute("href", href)
            .with_attributes(attrs)
            .with_child(Output::text(shown))
            .into())
    }
}

/// The standard `:wiki[Page#anchor|Display]` matcher (C2-X-057) with a link
/// renderer.
#[must_use]
pub fn wikilinks(options: WikilinksOptions) -> Bundle {
    let classes = options
        .css_class
        .as_deref()
        .unwrap_or("wikilink")
        .split(' ')
        .filter(|c| !c.is_empty())
        .map(str::to_string)
        .collect::<Vec<_>>();
    let generate = options.url_generator;
    let link = || {
        Box::new(InPlace(Link {
            generate: generate.clone(),
            classes: classes.clone(),
            new_window: options.new_window,
        })) as Box<dyn ArenaRenderer>
    };
    Bundle {
        extensions: vec![Extension {
            trusted_raw: false,
            declaration: declaration("carve.wiki", &[]),
            renderers: vec![(Channel::Interactive, link()), (Channel::BuildTime, link())],
            transform: None,
        }],
        host: super::HostFields::default(),
        matchers: vec![Matcher {
            extension: "carve.wiki".into(),
            form: Form::Inline,
            name: "wiki".into(),
            claimer: super::ClaimerSlot::Engine(Engine(claim)),
        }],
    }
}
