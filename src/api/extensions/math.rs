//! `mathBlock` (carve-js#5068).

use super::{
    Bundle, Claim, Form, Made, Matcher, Parts, bare_fallback, classes, declaration, fence_source,
    key_values, moved_fallback, payload_text, typed, typed_payload, with_attrs,
};
use crate::api::extension::JsonRenderer;
use crate::api::{Channel, Error, Extension, RenderContext, Renderer};
use serde_json::{Value, json};
use std::sync::Arc;

/// Server-side math for static mode: TeX and whether it is display math in,
/// `MathML` or HTML out.
pub type MathBuilder = Arc<dyn Fn(&str, bool) -> String + Send + Sync>;

/// The options of [`math_block`].
#[derive(Clone, Default)]
#[non_exhaustive]
pub struct MathBlockOptions {
    /// The fence language of a display-math block; default `math`.
    pub language: Option<String>,
    /// C2-X-052: without it static mode writes the fallback.
    pub build: Option<MathBuilder>,
}

const NAME: &str = "carve.mathBlock";

fn open(node: &Value, cx: &RenderContext<'_>) -> String {
    let attrs = node.get("attrs");
    let mut cls = vec![Value::from("math"), Value::from("display")];
    cls.extend(classes(attrs));
    let mut keys = key_values(attrs);
    keys.retain(|pair| {
        !pair
            .get(0)
            .and_then(Value::as_str)
            .is_some_and(|name| name.eq_ignore_ascii_case("role"))
    });
    keys.push(json!(["role", "math"]));
    format!("<div{}>", cx.attributes_json(&with_attrs(node, cls, keys)))
}

/// [`open`] of a typed node.
fn typed_open(node: &crate::ast::BlockExtension<'_>, cx: &RenderContext<'_>) -> String {
    let mut parts = Parts::of(node.attrs).with_classes(&["math", "display"]);
    parts
        .key_values
        .retain(|(name, _)| !name.eq_ignore_ascii_case("role"));
    parts.key_values.push(("role", "math"));
    format!("<div{}>", cx.write_parts(&parts, node.pos.as_ref()))
}

struct Interactive;

impl JsonRenderer for Interactive {
    fn render_json(&self, node: &Value, cx: &RenderContext<'_>) -> Result<String, Error> {
        Ok(format!(
            "{}\\[{}\\]</div>",
            open(node, cx),
            crate::html::esc::text_str(fence_source(payload_text(node)))
        ))
    }

    fn render_typed(
        &self,
        node: &crate::ast::Node<'_>,
        cx: &RenderContext<'_>,
    ) -> Option<Result<String, Error>> {
        let node = typed(node)?;
        Some(Ok(format!(
            "{}\\[{}\\]</div>",
            typed_open(node, cx),
            crate::html::esc::text_str(fence_source(typed_payload(node)))
        )))
    }
}

struct BuildTime(MathBuilder);

impl JsonRenderer for BuildTime {
    fn render_json(&self, node: &Value, cx: &RenderContext<'_>) -> Result<String, Error> {
        Ok(format!(
            "{}{}</div>",
            open(node, cx),
            (self.0)(fence_source(payload_text(node)), true)
        ))
    }

    fn render_typed(
        &self,
        node: &crate::ast::Node<'_>,
        cx: &RenderContext<'_>,
    ) -> Option<Result<String, Error>> {
        let node = typed(node)?;
        Some(Ok(format!(
            "{}{}</div>",
            typed_open(node, cx),
            (self.0)(fence_source(typed_payload(node)), true)
        )))
    }
}

fn claim(claim: &Claim<'_>) -> Option<Value> {
    if claim.form != Form::Fence {
        return None;
    }
    let value = claim
        .json
        .get("value")
        .cloned()
        .unwrap_or_else(|| "".into());
    Some(json!({
        "type": "block_extension",
        "name": NAME,
        "version": "1",
        "children": [],
        "payload": [{"format": "application/x-tex", "value": value}],
        "fallback": [bare_fallback(claim.json)],
    }))
}

fn claim_typed<'a>(
    _name: &str,
    node: &mut crate::ast::Node<'a>,
    arena: &'a crate::Arena,
) -> Option<Made<'a>> {
    let crate::ast::Node::CodeBlock(code) = node else {
        return None;
    };
    let value = code.value;
    Some(Made {
        props: None,
        payload: Some(json!([{"format": "application/x-tex", "value": value}])),
        slots: None,
        fallback: moved_fallback(node, arena),
    })
}

/// A `math` fence as `<div class="math display">\[...\]</div>`, the
/// delimiters `KaTeX` and `MathJax` read for display math.
#[must_use]
pub fn math_block(options: MathBlockOptions) -> Bundle {
    let mut renderers: Vec<(Channel, Box<dyn Renderer>)> =
        vec![(Channel::Interactive, Box::new(Interactive))];
    if let Some(build) = options.build {
        renderers.push((Channel::BuildTime, Box::new(BuildTime(build))));
    }
    Bundle {
        extensions: vec![Extension {
            trusted_raw: true,
            declaration: declaration(NAME, &[]),
            renderers,
            transform: None,
        }],
        host: super::HostFields::default(),
        matchers: vec![Matcher {
            extension: NAME.into(),
            form: Form::Fence,
            name: options.language.unwrap_or_else(|| "math".into()),
            claimer: super::ClaimerSlot::Typed(super::TypedEngine(
                claim,
                super::Typed(claim_typed),
            )),
        }],
    }
}
