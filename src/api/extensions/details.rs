//! `details` and `spoiler` (carve-js#5070).

use super::apparatus::output_attrs;
use super::{Bundle, Claim, Engine, Form, Matcher, declaration};
use crate::api::extension::places::{InPlace, PlaceRenderer, Places, needs_block, slot};
use crate::api::{Channel, Element, Error, Extension, Output, RenderContext};
use crate::ast::{self, Node};
use crate::html::NodeOrigin;
use serde_json::{Value, json};

/// C2-X-042 precedent: the title as a `strong` paragraph, then the body.
fn titled_fallback(title: &[Value], body: &[Value]) -> Vec<Value> {
    let mut out = Vec::new();
    if !title.is_empty() {
        out.push(json!({"type": "paragraph", "children": [{"type": "strong", "children": title}]}));
    }
    out.extend(body.iter().cloned());
    out
}

fn disclosure(name: &str, claim: &Claim<'_>) -> Option<Value> {
    if claim.form != Form::Div {
        return None;
    }
    let title = claim
        .json
        .get("title")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let body = claim
        .json
        .get("children")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    Some(json!({
        "type": "block_extension",
        "name": name,
        "version": "1",
        "children": [],
        "slots": {"title": title, "body": body},
        "fallback": titled_fallback(&title, &body),
    }))
}

fn claim_details(claim: &Claim<'_>) -> Option<Value> {
    disclosure("carve.details", claim)
}

fn claim_spoiler_block(claim: &Claim<'_>) -> Option<Value> {
    disclosure("carve.spoilerBlock", claim)
}

fn claim_spoiler(claim: &Claim<'_>) -> Option<Value> {
    if claim.form != Form::Inline {
        return None;
    }
    let children = claim
        .json
        .get("children")
        .cloned()
        .unwrap_or_else(|| json!([]));
    Some(json!({
        "type": "inline_extension",
        "name": "carve.spoiler",
        "version": "1",
        "children": children.clone(),
        "fallback": children,
    }))
}

fn blank_title_edge(node: &Node<'_>) -> bool {
    match node {
        Node::SoftBreak(_) => true,
        Node::Text(text) => text.value.trim().is_empty(),
        _ => false,
    }
}

/// The title without its blank ends, or `label` where nothing is left.
fn title_output<'n, 'a>(node: &'n Node<'a>, label: &str, places: &Places<'n, 'a>) -> Output {
    let title = slot(node, "title").unwrap_or_default();
    let shown = |node: &Node<'_>| !blank_title_edge(node);
    let range = title
        .iter()
        .position(shown)
        .zip(title.iter().rposition(shown));
    let Some(title) = range.and_then(|(start, end)| title.get(start..=end)) else {
        return Output::text(label);
    };
    let blank = |node: Option<&Node<'_>>, trim: fn(&str) -> &str| match node {
        Some(Node::Text(text)) => text.value.len() - trim(text.value).len(),
        _ => 0,
    };
    let cut = (
        blank(title.first(), str::trim_start),
        blank(title.last(), str::trim_end),
    );
    places.inlines_cut(title, cut)
}

fn container_output<'n, 'a>(
    element: Element,
    heading: Element,
    node: &'n Node<'a>,
    places: &Places<'n, 'a>,
    cx: &RenderContext<'_>,
) -> Output {
    let indent = "  ".repeat(cx.block_depth());
    let body = slot(node, "body").unwrap_or_default();
    let mut children = vec![Output::text(format!("\n{indent}  ")), heading.into()];
    if !body.is_empty() {
        children.push(Output::text("\n"));
        children.push(places.blocks(body, Some(cx.block_depth() + 1)));
    }
    children.push(Output::text(format!("\n{indent}")));
    element.with_children(children).into()
}

fn disclosure_output<'n, 'a>(
    node: &'n Node<'a>,
    origin: &NodeOrigin<'_, '_>,
    places: &Places<'n, 'a>,
    cx: &RenderContext<'_>,
    (label, base): (&str, &[&str]),
) -> Output {
    let shell = origin.shell(node);
    let authored_open = shell
        .attrs()
        .is_some_and(|attrs| attrs.get("open").is_some());
    let mut details = Element::new("details");
    if cx.mode() == crate::options::Mode::Static && !authored_open {
        details = details.with_flag("open");
    }
    details = details.with_attributes(output_attrs(&shell, cx, base, &[]));
    let summary = Element::new("summary").with_child(title_output(node, label, places));
    container_output(details, summary, node, places, cx)
}

struct Details;

impl PlaceRenderer for Details {
    fn render<'n, 'a>(
        &self,
        node: &'n ast::Node<'a>,
        origin: &NodeOrigin<'_, '_>,
        places: &Places<'n, 'a>,
        cx: &RenderContext<'_>,
    ) -> Result<Output, Error> {
        needs_block(node, "disclosure")?;
        let label = cx.label("carve.details").unwrap_or("Details");
        Ok(disclosure_output(node, origin, places, cx, (label, &[])))
    }
}

/// The options of [`details`]; it takes none yet.
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct DetailsOptions {}

/// `::: details "Title"` as a native disclosure; static mode writes it expanded.
#[must_use]
pub fn details(_options: DetailsOptions) -> Bundle {
    Bundle {
        extensions: vec![Extension {
            trusted_raw: false,
            declaration: declaration("carve.details", &["title", "body"]),
            renderers: vec![
                (Channel::Interactive, Box::new(InPlace(Details))),
                (Channel::BuildTime, Box::new(InPlace(Details))),
            ],
            transform: None,
        }],
        host: super::HostFields::default(),
        matchers: vec![Matcher {
            extension: "carve.details".into(),
            form: Form::Div,
            name: "details".into(),
            claimer: super::ClaimerSlot::Engine(Engine(claim_details)),
        }],
    }
}

struct SpoilerInline(bool);

impl SpoilerInline {
    /// Hiding means nothing offline, so static output is revealed.
    const fn classes(&self) -> &'static [&'static str] {
        if self.0 {
            &["spoiler", "spoiler-revealed"]
        } else {
            &["spoiler"]
        }
    }
}

// C2-X-064: the content is in `children`, which resolution visits (C2-X-032).
impl PlaceRenderer for SpoilerInline {
    fn render<'n, 'a>(
        &self,
        node: &'n ast::Node<'a>,
        origin: &NodeOrigin<'_, '_>,
        places: &Places<'n, 'a>,
        cx: &RenderContext<'_>,
    ) -> Result<Output, Error> {
        let Node::InlineExtension(extension) = node else {
            return Err(Error::option(
                "renderer",
                "spoiler needs an inline extension",
            ));
        };
        let attrs = output_attrs(&origin.shell(node), cx, self.classes(), &[]);
        Ok(Element::new("span")
            .with_attributes(attrs)
            .with_child(places.inlines(extension.children))
            .into())
    }
}

struct SpoilerBlock(bool);

impl PlaceRenderer for SpoilerBlock {
    fn render<'n, 'a>(
        &self,
        node: &'n ast::Node<'a>,
        origin: &NodeOrigin<'_, '_>,
        places: &Places<'n, 'a>,
        cx: &RenderContext<'_>,
    ) -> Result<Output, Error> {
        needs_block(node, "disclosure")?;
        let label = cx.label("carve.spoilerBlock").unwrap_or("Spoiler");
        if !self.0 {
            let look = (label, &["spoiler"][..]);
            return Ok(disclosure_output(node, origin, places, cx, look));
        }
        let classes = &["spoiler", "spoiler-revealed"];
        let section = Element::new("section").with_attributes(output_attrs(
            &origin.shell(node),
            cx,
            classes,
            &[],
        ));
        let heading = Element::new("h3")
            .with_attribute("class", "spoiler-title")
            .with_child(title_output(node, label, places));
        Ok(container_output(section, heading, node, places, cx))
    }
}

/// The options of [`spoiler`]; it takes none yet.
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct SpoilerOptions {}

/// `:spoiler[text]` and `::: spoiler "Title"`: hidden by the host
/// stylesheet or a disclosure, revealed in static mode.
#[must_use]
pub fn spoiler(_options: SpoilerOptions) -> Bundle {
    Bundle {
        extensions: vec![
            Extension {
                trusted_raw: false,
                declaration: declaration("carve.spoiler", &[]),
                renderers: vec![
                    (
                        Channel::Interactive,
                        Box::new(InPlace(SpoilerInline(false))),
                    ),
                    (Channel::BuildTime, Box::new(InPlace(SpoilerInline(true)))),
                ],
                transform: None,
            },
            Extension {
                trusted_raw: false,
                declaration: declaration("carve.spoilerBlock", &["title", "body"]),
                renderers: vec![
                    (Channel::Interactive, Box::new(InPlace(SpoilerBlock(false)))),
                    (Channel::BuildTime, Box::new(InPlace(SpoilerBlock(true)))),
                ],
                transform: None,
            },
        ],
        host: super::HostFields::default(),
        matchers: vec![
            Matcher {
                extension: "carve.spoiler".into(),
                form: Form::Inline,
                name: "spoiler".into(),
                claimer: super::ClaimerSlot::Engine(Engine(claim_spoiler)),
            },
            Matcher {
                extension: "carve.spoilerBlock".into(),
                form: Form::Div,
                name: "spoiler".into(),
                claimer: super::ClaimerSlot::Engine(Engine(claim_spoiler_block)),
            },
        ],
    }
}
