//! `mathBlock` (carve-js#5068).

use super::apparatus::output_attrs;
use super::{
    Bundle, Claim, Form, Made, Matcher, bare_fallback, declaration, fence_source, moved_fallback,
};
use crate::api::extension::ArenaRenderer;
use crate::api::{Attribute, Channel, Element, Error, Extension, Output, RenderContext};
use serde_json::{Value, json};
use std::sync::Arc;

/// What a [`MathBuilder`] is called with.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct MathRequest<'a> {
    /// The TeX source.
    pub tex: &'a str,
    /// Whether it is display math.
    pub display: bool,
}

/// Server-side math for static mode: TeX in, `MathML` or HTML out. An error
/// writes the fallback with `extension-renderer-failed` (C2-X-050).
#[derive(Clone)]
pub struct MathBuilder(Arc<MathFn>);

/// The host function of a [`MathBuilder`].
pub type MathFn = dyn Fn(&MathRequest<'_>) -> Result<String, Error> + Send + Sync;

impl MathBuilder {
    /// The builder of a host function.
    pub fn new(
        call: impl Fn(&MathRequest<'_>) -> Result<String, Error> + Send + Sync + 'static,
    ) -> Self {
        Self(Arc::new(call))
    }

    pub(crate) fn call(&self, request: &MathRequest<'_>) -> Result<String, Error> {
        (self.0)(request)
    }
}

impl std::fmt::Debug for MathBuilder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("MathBuilder(..)")
    }
}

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

fn math_node(node: &crate::ast::owned::Node) -> Result<&crate::ast::owned::BlockExtension, Error> {
    let crate::ast::owned::Node::BlockExtension(extension) = node else {
        return Err(Error::option("renderer", "math needs a block extension"));
    };
    Ok(extension)
}

fn tex(node: &crate::ast::owned::BlockExtension) -> &str {
    fence_source(
        node.payload
            .as_ref()
            .and_then(|entries| entries.first())
            .and_then(|entry| entry.value.as_str())
            .unwrap_or(""),
    )
}

fn math_output(node: &crate::ast::owned::Node, cx: &RenderContext<'_>, content: Output) -> Output {
    let mut attrs = output_attrs(node, cx, &["math", "display"], &["role"]);
    let before_source = if cx.source_lines() && node.pos().is_some() {
        attrs
            .iter()
            .position(|attr| attr.name == "data-source-line")
            .unwrap_or(attrs.len())
    } else {
        attrs.len()
    };
    attrs.insert(before_source, Attribute::new("role", "math"));
    Element::new("div")
        .with_attributes(attrs)
        .with_child(content)
        .into()
}

struct Interactive;

impl ArenaRenderer for Interactive {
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
        Ok(math_output(
            node,
            cx,
            Output::text(format!("\\[{}\\]", tex(math_node(node)?))),
        ))
    }
}

struct BuildTime(MathBuilder);

impl ArenaRenderer for BuildTime {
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
        let built = self.0.call(&MathRequest {
            tex: tex(math_node(node)?),
            display: true,
        })?;
        Ok(math_output(node, cx, Output::raw(built)))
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
        payload: Some(vec![crate::ast::owned::ExtensionPayload::new(
            "application/x-tex",
            value.into(),
        )]),
        slots: None,
        fallback: moved_fallback(node, arena, true),
    })
}

/// A `math` fence as `<div class="math display">\[...\]</div>`, the
/// delimiters `KaTeX` and `MathJax` read for display math.
#[must_use]
pub fn math_block(options: MathBlockOptions) -> Bundle {
    let mut renderers: Vec<(Channel, Box<dyn ArenaRenderer>)> =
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
