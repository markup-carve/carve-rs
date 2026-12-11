//! `fencedRender` and its diagram presets (carve-js#5068).

use super::{
    Bundle, Claim, Form, Made, Matcher, Parts, authored, bare_fallback, classes, declaration,
    fence_source, key_values, moved_fallback, payload_text, typed, typed_payload, with_attrs,
};
use crate::api::extension::{ArenaRenderer, JsonRenderer};
use crate::api::{Channel, Error, Extension, RenderContext};
use serde_json::{Value, json};
use std::sync::Arc;

/// How a [`fenced_render`] instance places the fence body.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum ContentMode {
    /// Escaped text in the element.
    #[default]
    Text,
    /// A `<script type="application/json">` in the element.
    Json,
}

/// The wrapper element of a [`fenced_render`] instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Tag {
    /// Selects the `Pre` form.
    Pre,
    /// Selects the `Div` form.
    Div,
}

impl Tag {
    const fn name(self) -> &'static str {
        match self {
            Self::Pre => "pre",
            Self::Div => "div",
        }
    }
}

/// What a [`DiagramBuilder`] is called with.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct DiagramRequest<'a> {
    /// The diagram source, the fence body without its final line feed.
    pub source: &'a str,
}

/// A host build-time renderer: diagram source in, self-contained HTML out.
/// An error writes the fallback code block with `extension-renderer-failed`
/// (C2-X-050).
#[derive(Clone)]
pub struct DiagramBuilder(Arc<DiagramFn>);

/// The host function of a [`DiagramBuilder`].
pub type DiagramFn = dyn Fn(&DiagramRequest<'_>) -> Result<String, Error> + Send + Sync;

impl DiagramBuilder {
    /// The builder of a host function.
    pub fn new(
        call: impl Fn(&DiagramRequest<'_>) -> Result<String, Error> + Send + Sync + 'static,
    ) -> Self {
        Self(Arc::new(call))
    }

    pub(crate) fn call(&self, request: &DiagramRequest<'_>) -> Result<String, Error> {
        (self.0)(request)
    }
}

impl std::fmt::Debug for DiagramBuilder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("DiagramBuilder(..)")
    }
}

/// The options of [`fenced_render`].
#[derive(Clone, Default)]
#[non_exhaustive]
pub struct FencedRenderOptions {
    /// The fence language words the instance claims.
    pub language: Vec<String>,
    /// The class of the output element; default the first language word.
    pub css_class: Option<String>,
    /// Default `div` in json mode, else `pre`.
    pub tag: Option<Tag>,
    /// How the fenced body is represented in HTML.
    pub content_mode: ContentMode,
    /// Wraps the output in `<figure class="{figure_class}">`.
    pub wrap_in_figure: bool,
    /// Default `{css_class}-figure`.
    pub figure_class: Option<String>,
    /// The accessible name written with `role="img"`; default the css class,
    /// `""` writes neither.
    pub label: Option<String>,
    /// C2-X-052: registers the build-time channel; without it static mode
    /// writes the fallback code block.
    pub build: Option<DiagramBuilder>,
}

/// The options a preset passes through.
#[derive(Clone, Default)]
#[non_exhaustive]
pub struct PresetOptions {
    /// The CSS class added to the output element.
    pub css_class: Option<String>,
    /// The output HTML element, when selected explicitly.
    pub tag: Option<Tag>,
    /// Whether to wrap the output in a figure.
    pub wrap_in_figure: bool,
    /// The class added to the figure wrapper.
    pub figure_class: Option<String>,
    /// The visible or accessible label.
    pub label: Option<String>,
    /// An optional build-time renderer.
    pub build: Option<DiagramBuilder>,
}

impl PresetOptions {
    fn with(self, language: &[&str], content_mode: ContentMode) -> FencedRenderOptions {
        FencedRenderOptions {
            language: language.iter().map(|w| (*w).to_string()).collect(),
            css_class: self.css_class,
            tag: self.tag,
            content_mode,
            wrap_in_figure: self.wrap_in_figure,
            figure_class: self.figure_class,
            label: self.label,
            build: self.build,
        }
    }
}

/// The qualified name of the fence `word` of a [`fenced_render`] instance.
#[must_use]
pub(crate) fn fenced_render_name(word: &str) -> String {
    format!("carve.fencedRender.{word}")
}

struct Look {
    mode: ContentMode,
    css_class: String,
    tag: Tag,
    figure: Option<String>,
    label: String,
}

impl Look {
    /// The css class ahead of the author's classes; `role="img"` never
    /// without a name, the author's own winning.
    fn attributes(&self, node: &Value, cx: &RenderContext<'_>) -> String {
        let attrs = node.get("attrs");
        let authored_name = authored(attrs, "aria-label") || authored(attrs, "aria-labelledby");
        let write_name = !self.label.is_empty() && !authored_name;
        let write_role = !authored(attrs, "role") && (authored_name || !self.label.is_empty());
        let mut kv = key_values(attrs);
        if write_role {
            kv.push(json!(["role", "img"]));
        }
        if write_name {
            kv.push(json!(["aria-label", self.label]));
        }
        let mut cls = vec![Value::from(self.css_class.as_str())];
        cls.extend(classes(attrs));
        let title = node.pointer("/source/title").and_then(Value::as_str);
        match title.filter(|_| !authored(attrs, "title")) {
            Some(title) => {
                kv.insert(0, json!(["title", ""]));
                with_title(&cx.attributes_json(&with_attrs(node, cls, kv)), title)
            }
            None => cx.attributes_json(&with_attrs(node, cls, kv)),
        }
    }

    /// [`Look::attributes`] of a typed node.
    fn typed_attributes(
        &self,
        node: &crate::ast::BlockExtension<'_>,
        cx: &RenderContext<'_>,
    ) -> String {
        let parts = Parts::of(node.attrs);
        let authored_name = parts.authored("aria-label") || parts.authored("aria-labelledby");
        let write_name = !self.label.is_empty() && !authored_name;
        let write_role = !parts.authored("role") && (authored_name || !self.label.is_empty());
        let title = node
            .source
            .and_then(|s| s.title)
            .filter(|_| !parts.authored("title"));
        let mut parts = parts.with_classes(&[self.css_class.as_str()]);
        if title.is_some() {
            parts.key_values.insert(0, ("title", ""));
        }
        if write_role {
            parts.key_values.push(("role", "img"));
        }
        if write_name {
            parts.key_values.push(("aria-label", self.label.as_str()));
        }
        let html = cx.write_parts(&parts, node.pos.as_ref());
        match title {
            Some(title) => with_title(&html, title),
            None => html,
        }
    }

    fn interactive(&self, payload: &str, attributes: &str, cx: &RenderContext<'_>) -> String {
        let source = fence_source(payload);
        let body = match self.mode {
            ContentMode::Json => format!(
                r#"<script type="application/json">{}</script>"#,
                guard_script(source)
            ),
            // `>` stays so arrow syntax reaches the client library as written.
            ContentMode::Text => source.replace('&', "&amp;").replace('<', "&lt;"),
        };
        let tag = self.tag.name();
        self.figure(format!("<{tag}{attributes}>{body}</{tag}>"), cx)
    }

    fn figure(&self, html: String, cx: &RenderContext<'_>) -> String {
        match self.figure.as_ref().filter(|_| !cx.captioned) {
            Some(class) => format!(
                r#"<figure class="{}">{html}</figure>"#,
                crate::api::extension::escape_attribute(class)
            ),
            None => html,
        }
    }
}

/// The quoted fence title is plain text, not an authored key for URL
/// filtering: the host places an empty `title`, then its escaped value fills it.
fn with_title(html: &str, title: &str) -> String {
    let filled = format!(
        r#" title="{}""#,
        crate::api::extension::escape_attribute(title)
    );
    html.replacen(r#" title="""#, &filled, 1)
}

/// `</` would close the script early, and `<!--` followed by `<script` would
/// keep the closing tag from closing it; both are rewritten as JSON escapes.
fn guard_script(source: &str) -> String {
    source.replace("</", "<\\/").replace("<!--", "<\\u0021--")
}

struct Interactive(Arc<Look>);

impl JsonRenderer for Interactive {
    fn render_json(&self, node: &Value, cx: &RenderContext<'_>) -> Result<String, Error> {
        let look = &self.0;
        Ok(look.interactive(payload_text(node), &look.attributes(node, cx), cx))
    }

    fn render_typed(
        &self,
        node: &crate::ast::Node<'_>,
        cx: &RenderContext<'_>,
    ) -> Option<Result<String, Error>> {
        let node = typed(node)?;
        let look = &self.0;
        Some(Ok(look.interactive(
            typed_payload(node),
            &look.typed_attributes(node, cx),
            cx,
        )))
    }
}

struct BuildTime(Arc<Look>, DiagramBuilder);

impl JsonRenderer for BuildTime {
    fn render_json(&self, node: &Value, cx: &RenderContext<'_>) -> Result<String, Error> {
        let look = &self.0;
        let built = self.1.call(&DiagramRequest {
            source: fence_source(payload_text(node)),
        })?;
        Ok(look.figure(
            format!("<div{}>{built}</div>", look.attributes(node, cx)),
            cx,
        ))
    }

    fn render_typed(
        &self,
        node: &crate::ast::Node<'_>,
        cx: &RenderContext<'_>,
    ) -> Option<Result<String, Error>> {
        let node = typed(node)?;
        let look = &self.0;
        let built = match self.1.call(&DiagramRequest {
            source: fence_source(typed_payload(node)),
        }) {
            Ok(built) => built,
            Err(e) => return Some(Err(e)),
        };
        Some(Ok(look.figure(
            format!("<div{}>{built}</div>", look.typed_attributes(node, cx)),
            cx,
        )))
    }
}

fn claim_fence(claim: &Claim<'_>) -> Option<Value> {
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
        "name": fenced_render_name(claim.name),
        "version": "1",
        "children": [],
        "props": {"language": claim.name},
        "payload": [{"format": "text/plain", "value": value}],
        "fallback": [bare_fallback(claim.json)],
    }))
}

fn claim_fence_typed<'a>(
    name: &str,
    node: &mut crate::ast::Node<'a>,
    arena: &'a crate::Arena,
) -> Option<Made<'a>> {
    let crate::ast::Node::CodeBlock(code) = node else {
        return None;
    };
    let value = code.value;
    Some(Made {
        props: Some(std::iter::once(("language".to_string(), name.into())).collect()),
        payload: Some(vec![crate::ast::owned::ExtensionPayload::new(
            "text/plain",
            value.into(),
        )]),
        slots: None,
        fallback: moved_fallback(node, arena),
    })
}

/// A bundle that claims the fences of `options.language` and renders each
/// as a diagram element for a client library, or through `options.build`
/// in static mode.
///
/// # Errors
///
/// [`Error::Option`] when no language word is given.
pub fn fenced_render(options: FencedRenderOptions) -> Result<Bundle, Error> {
    let words: Vec<String> = options
        .language
        .into_iter()
        .filter(|w| !w.is_empty())
        .collect();
    let Some(first) = words.first() else {
        return Err(Error::option(
            "language",
            "fencedRender requires at least one non-empty language word",
        ));
    };
    let css_class = options.css_class.unwrap_or_else(|| first.clone());
    let look = Arc::new(Look {
        mode: options.content_mode,
        tag: options.tag.unwrap_or(match options.content_mode {
            ContentMode::Json => Tag::Div,
            ContentMode::Text => Tag::Pre,
        }),
        figure: options.wrap_in_figure.then(|| {
            options
                .figure_class
                .clone()
                .unwrap_or_else(|| format!("{css_class}-figure"))
        }),
        label: options.label.unwrap_or_else(|| css_class.clone()),
        css_class,
    });
    let mut bundle = Bundle::default();
    for word in &words {
        let name = fenced_render_name(word);
        let mut renderers: Vec<(Channel, Box<dyn ArenaRenderer>)> =
            vec![(Channel::Interactive, Box::new(Interactive(look.clone())))];
        if let Some(build) = &options.build {
            renderers.push((
                Channel::BuildTime,
                Box::new(BuildTime(look.clone(), build.clone())),
            ));
        }
        bundle.extensions.push(Extension {
            trusted_raw: true,
            declaration: declaration(&name, &[]),
            renderers,
            transform: None,
        });
        bundle.matchers.push(Matcher {
            extension: name,
            form: Form::Fence,
            name: word.clone(),
            claimer: super::ClaimerSlot::Typed(super::TypedEngine(
                claim_fence,
                super::Typed(claim_fence_typed),
            )),
        });
    }
    Ok(bundle)
}

fn preset(options: PresetOptions, words: &[&str], mode: ContentMode) -> Bundle {
    fenced_render(options.with(words, mode)).unwrap_or_default()
}

fn class_default(mut options: PresetOptions, class: &str) -> PresetOptions {
    options.css_class.get_or_insert_with(|| class.to_string());
    options
}

/// Creates the `mermaid` extension bundle.
#[must_use]
pub fn mermaid(options: PresetOptions) -> Bundle {
    preset(options, &["mermaid"], ContentMode::Text)
}

/// Creates the `d2` extension bundle.
#[must_use]
pub fn d2(options: PresetOptions) -> Bundle {
    preset(options, &["d2"], ContentMode::Text)
}

/// Claims `dot` and `graphviz`, class `graphviz`.
#[must_use]
pub fn graphviz(options: PresetOptions) -> Bundle {
    preset(
        class_default(options, "graphviz"),
        &["dot", "graphviz"],
        ContentMode::Text,
    )
}

/// Creates the `wavedrom` extension bundle.
#[must_use]
pub fn wavedrom(options: PresetOptions) -> Bundle {
    preset(options, &["wavedrom"], ContentMode::Text)
}

/// Creates the `abc` extension bundle.
#[must_use]
pub fn abc(options: PresetOptions) -> Bundle {
    preset(options, &["abc"], ContentMode::Text)
}

/// Claims `plantuml` and `puml`, class `plantuml`.
#[must_use]
pub fn plantuml(options: PresetOptions) -> Bundle {
    preset(
        class_default(options, "plantuml"),
        &["plantuml", "puml"],
        ContentMode::Text,
    )
}

/// Claims `vega-lite` in json mode.
#[must_use]
pub fn vega_lite(options: PresetOptions) -> Bundle {
    preset(options, &["vega-lite"], ContentMode::Json)
}

/// Claims `chart` in json mode.
#[must_use]
pub fn chart(options: PresetOptions) -> Bundle {
    preset(options, &["chart"], ContentMode::Json)
}

/// Build-time renderers for [`presets`], keyed by the preset's css class.
#[derive(Clone, Default)]
#[non_exhaustive]
pub struct PresetBuilders {
    /// Optional build-time renderer for mermaid.
    pub mermaid: Option<DiagramBuilder>,
    /// Optional build-time renderer for d2.
    pub d2: Option<DiagramBuilder>,
    /// Optional build-time renderer for graphviz.
    pub graphviz: Option<DiagramBuilder>,
    /// Optional build-time renderer for wavedrom.
    pub wavedrom: Option<DiagramBuilder>,
    /// Optional build-time renderer for abc.
    pub abc: Option<DiagramBuilder>,
    /// Optional build-time renderer for plantuml.
    pub plantuml: Option<DiagramBuilder>,
    /// Optional build-time renderer for vega lite.
    pub vega_lite: Option<DiagramBuilder>,
    /// Optional build-time renderer for chart.
    pub chart: Option<DiagramBuilder>,
}

/// Every diagram preset; claims `mermaid`, `d2`, `dot`, `graphviz`,
/// `wavedrom`, `abc`, `plantuml`, `puml`, `vega-lite` and `chart`.
#[must_use]
pub fn presets(builders: PresetBuilders) -> Bundle {
    let with = |build: Option<DiagramBuilder>| PresetOptions {
        build,
        ..PresetOptions::default()
    };
    Bundle::merge([
        mermaid(with(builders.mermaid)),
        d2(with(builders.d2)),
        graphviz(with(builders.graphviz)),
        wavedrom(with(builders.wavedrom)),
        abc(with(builders.abc)),
        plantuml(with(builders.plantuml)),
        vega_lite(with(builders.vega_lite)),
        chart(with(builders.chart)),
    ])
}

/// The preset that claims the fence `word`, restricted to that word, with
/// default options; the form the JSON boundary selects.
pub(super) fn preset_word(word: &str) -> Option<Bundle> {
    let mut bundle = match word {
        "mermaid" => mermaid(PresetOptions::default()),
        "d2" => d2(PresetOptions::default()),
        "dot" | "graphviz" => graphviz(PresetOptions::default()),
        "wavedrom" => wavedrom(PresetOptions::default()),
        "abc" => abc(PresetOptions::default()),
        "plantuml" | "puml" => plantuml(PresetOptions::default()),
        "vega-lite" => vega_lite(PresetOptions::default()),
        "chart" => chart(PresetOptions::default()),
        _ => return None,
    };
    bundle.matchers.retain(|m| m.name == word);
    let name = fenced_render_name(word);
    bundle.extensions.retain(|e| e.declaration.name == name);
    Some(bundle)
}
