//! `details` and `spoiler` (carve-js#5070).

use super::{
    Bundle, Claim, Engine, Form, Matcher, authored, classes, declaration, key_values, with_attrs,
};
use crate::api::extension::JsonRenderer;
use crate::api::{Channel, Error, Extension, RenderContext};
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

/// `node` with `base` ahead of its classes, written as attributes.
fn attrs_with(node: &Value, base: &[&str], cx: &RenderContext<'_>) -> String {
    let attrs = node.get("attrs");
    let mut cls: Vec<Value> = base.iter().map(|c| Value::from(*c)).collect();
    cls.extend(classes(attrs));
    cx.attributes_json(&with_attrs(node, cls, key_values(attrs)))
}

/// Structural lines around a body already rendered at its own depth.
fn container(head: &str, inner: &str, body: &str, tail: &str, cx: &RenderContext<'_>) -> String {
    let indent = "  ".repeat(cx.block_depth());
    let mut out = format!("{head}\n{indent}  {inner}");
    if !body.is_empty() {
        out.push('\n');
        out.push_str(body);
    }
    out.push('\n');
    out.push_str(&indent);
    out.push_str(tail);
    out
}

fn summary(node: &Value, label: &str, cx: &RenderContext<'_>) -> Result<String, Error> {
    let slot = node
        .pointer("/slots/title")
        .cloned()
        .unwrap_or_else(|| json!([]));
    let text = if slot.as_array().is_some_and(|s| !s.is_empty()) {
        cx.render_inlines_json(&slot)?.trim().to_string()
    } else {
        String::new()
    };
    Ok(if text.is_empty() {
        crate::html::esc::text_str(label)
    } else {
        text
    })
}

fn body(node: &Value, cx: &RenderContext<'_>) -> Result<String, Error> {
    cx.render_blocks_at(
        node.pointer("/slots/body").unwrap_or(&json!([])),
        cx.block_depth() + 1,
    )
}

/// The disclosure of a titled div; `open` in static mode unless authored.
fn render_disclosure(
    node: &Value,
    cx: &RenderContext<'_>,
    label: &str,
    base: &[&str],
) -> Result<String, Error> {
    let open = cx.mode() == crate::options::Mode::Static && !authored(node.get("attrs"), "open");
    let body = body(node, cx)?;
    Ok(container(
        &format!(
            "<details{}{}>",
            if open { " open" } else { "" },
            attrs_with(node, base, cx)
        ),
        &format!("<summary>{}</summary>", summary(node, label, cx)?),
        &body,
        "</details>",
        cx,
    ))
}

struct Details;

impl JsonRenderer for Details {
    fn render_json(&self, node: &Value, cx: &RenderContext<'_>) -> Result<String, Error> {
        let label = cx.label("carve.details").unwrap_or("Details").to_string();
        render_disclosure(node, cx, &label, &[])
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
            trusted_raw: true,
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
impl JsonRenderer for SpoilerInline {
    fn render_json(&self, node: &Value, cx: &RenderContext<'_>) -> Result<String, Error> {
        let content = node.get("children").cloned().unwrap_or_else(|| json!([]));
        Ok(format!(
            "<span{}>{}</span>",
            attrs_with(node, self.classes(), cx),
            cx.render_inlines_json(&content)?
        ))
    }

    fn render_typed(
        &self,
        node: &crate::ast::Node<'_>,
        cx: &RenderContext<'_>,
    ) -> Option<Result<String, Error>> {
        let crate::ast::Node::InlineExtension(node) = node else {
            return None;
        };
        let parts = super::Parts::of(node.attrs).with_classes(self.classes());
        Some(Ok(format!(
            "<span{}>{}</span>",
            cx.write_parts(&parts, node.pos.as_ref()),
            cx.render_inline_nodes(node.children)
        )))
    }
}

struct SpoilerBlock(bool);

impl JsonRenderer for SpoilerBlock {
    fn render_json(&self, node: &Value, cx: &RenderContext<'_>) -> Result<String, Error> {
        let label = cx
            .label("carve.spoilerBlock")
            .unwrap_or("Spoiler")
            .to_string();
        if !self.0 {
            return render_disclosure(node, cx, &label, &["spoiler"]);
        }
        let body = body(node, cx)?;
        Ok(container(
            &format!(
                "<section{}>",
                attrs_with(node, &["spoiler", "spoiler-revealed"], cx)
            ),
            &format!(
                r#"<h3 class="spoiler-title">{}</h3>"#,
                summary(node, &label, cx)?
            ),
            &body,
            "</section>",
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
                trusted_raw: true,
                declaration: declaration("carve.spoiler", &[]),
                renderers: vec![
                    (Channel::Interactive, Box::new(SpoilerInline(false))),
                    (Channel::BuildTime, Box::new(SpoilerInline(true))),
                ],
                transform: None,
            },
            Extension {
                trusted_raw: true,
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
