//! `details` and `spoiler` (carve-js#5070).

use super::apparatus::output_attrs;
use super::{Bundle, Claim, Engine, Form, Matcher, declaration};
use crate::api::extension::ArenaRenderer;
use crate::api::{Channel, Element, Error, Extension, Output, RenderContext};
use crate::ast::owned::{BlockExtension, Children, Node};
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

fn block(node: &Node) -> Result<&BlockExtension, Error> {
    let Node::BlockExtension(extension) = node else {
        return Err(Error::option(
            "renderer",
            "disclosure needs a block extension",
        ));
    };
    Ok(extension)
}

fn slot<'a>(node: &'a BlockExtension, name: &str) -> &'a [Node] {
    node.slot(name).map_or(&[], Children::as_slice)
}

fn blank_title_edge(node: &Node) -> bool {
    match node {
        Node::SoftBreak(_) => true,
        Node::Text(text) => text.value.trim().is_empty(),
        _ => false,
    }
}

fn trimmed_title(nodes: &[Node]) -> Vec<Node> {
    let start = nodes.iter().position(|node| !blank_title_edge(node));
    let Some(start) = start else {
        return Vec::new();
    };
    let end = nodes
        .iter()
        .rposition(|node| !blank_title_edge(node))
        .map_or(start + 1, |at| at + 1);
    let mut title = nodes.get(start..end).unwrap_or_default().to_vec();
    if let Some(Node::Text(first)) = title.first_mut() {
        first.value = first.value.trim_start().to_owned().into();
    }
    if let Some(Node::Text(last)) = title.last_mut() {
        last.value = last.value.trim_end().to_owned().into();
    }
    title
}

fn title_output(node: &BlockExtension, label: &str, cx: &RenderContext<'_>) -> Output {
    let title = trimmed_title(slot(node, "title"));
    if title.is_empty() {
        Output::text(label)
    } else {
        cx.inlines(title.as_slice())
    }
}

fn container_output(
    element: Element,
    heading: Element,
    body: &[Node],
    cx: &RenderContext<'_>,
) -> Output {
    let indent = "  ".repeat(cx.block_depth());
    let mut children = vec![Output::text(format!("\n{indent}  ")), heading.into()];
    if !body.is_empty() {
        children.push(Output::text("\n"));
        children.push(cx.blocks_at(body, cx.block_depth() + 1));
    }
    children.push(Output::text(format!("\n{indent}")));
    element.with_children(children).into()
}

fn disclosure_output(
    node: &Node,
    cx: &RenderContext<'_>,
    label: &str,
    base: &[&str],
) -> Result<Output, Error> {
    let extension = block(node)?;
    let authored_open = extension.attrs.as_ref().is_some_and(|attrs| {
        attrs
            .key_values
            .iter()
            .any(|(key, _)| key.eq_ignore_ascii_case("open"))
    });
    let mut details = Element::new("details");
    if cx.mode() == crate::options::Mode::Static && !authored_open {
        details = details.with_flag("open");
    }
    details = details.with_attributes(output_attrs(node, cx, base, &[]));
    let summary = Element::new("summary").with_child(title_output(extension, label, cx));
    Ok(container_output(
        details,
        summary,
        slot(extension, "body"),
        cx,
    ))
}

struct Details;

impl ArenaRenderer for Details {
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
        let label = cx.label("carve.details").unwrap_or("Details");
        disclosure_output(node, cx, label, &[])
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
                (Channel::Interactive, Box::new(Details)),
                (Channel::BuildTime, Box::new(Details)),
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
impl ArenaRenderer for SpoilerInline {
    fn render_arena(
        &self,
        node: &crate::ast::Node<'_>,
        origin: &crate::html::NodeOrigin<'_, '_>,
        cx: &RenderContext<'_>,
    ) -> Result<Output, Error> {
        self.render_owned(&origin.node(node), cx)
    }

    fn render_owned(&self, node: &Node, cx: &RenderContext<'_>) -> Result<Output, Error> {
        let Node::InlineExtension(extension) = node else {
            return Err(Error::option(
                "renderer",
                "spoiler needs an inline extension",
            ));
        };
        Ok(Element::new("span")
            .with_attributes(output_attrs(node, cx, self.classes(), &[]))
            .with_child(cx.inlines(&extension.children))
            .into())
    }
}

struct SpoilerBlock(bool);

impl ArenaRenderer for SpoilerBlock {
    fn render_arena(
        &self,
        node: &crate::ast::Node<'_>,
        origin: &crate::html::NodeOrigin<'_, '_>,
        cx: &RenderContext<'_>,
    ) -> Result<Output, Error> {
        self.render_owned(&origin.node(node), cx)
    }

    fn render_owned(&self, node: &Node, cx: &RenderContext<'_>) -> Result<Output, Error> {
        let label = cx.label("carve.spoilerBlock").unwrap_or("Spoiler");
        if !self.0 {
            return disclosure_output(node, cx, label, &["spoiler"]);
        }
        let extension = block(node)?;
        let section = Element::new("section").with_attributes(output_attrs(
            node,
            cx,
            &["spoiler", "spoiler-revealed"],
            &[],
        ));
        let heading = Element::new("h3")
            .with_attribute("class", "spoiler-title")
            .with_child(title_output(extension, label, cx));
        Ok(container_output(
            section,
            heading,
            slot(extension, "body"),
            cx,
        ))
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
                    (Channel::Interactive, Box::new(SpoilerInline(false))),
                    (Channel::BuildTime, Box::new(SpoilerInline(true))),
                ],
                transform: None,
            },
            Extension {
                trusted_raw: false,
                declaration: declaration("carve.spoilerBlock", &["title", "body"]),
                renderers: vec![
                    (Channel::Interactive, Box::new(SpoilerBlock(false))),
                    (Channel::BuildTime, Box::new(SpoilerBlock(true))),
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

pub(super) fn spoiler_inline() -> Bundle {
    spoiler_part("carve.spoiler")
}

pub(super) fn spoiler_block() -> Bundle {
    spoiler_part("carve.spoilerBlock")
}

fn spoiler_part(name: &str) -> Bundle {
    let mut bundle = spoiler(SpoilerOptions::default());
    bundle.extensions.retain(|ext| ext.declaration.name == name);
    bundle.matchers.retain(|matcher| matcher.extension == name);
    bundle
}
