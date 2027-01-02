//! `codeGroup` (carve-js#5068).

use super::{Bundle, Claim, Form, Made, Matcher, declaration};
use crate::api::deep_view::{is_away, on_caller};
use crate::api::extension::ArenaRenderer;
use crate::api::{Attribute, Channel, Element, Error, Extension, Output, RenderContext};
use crate::ast::owned::{self, Node};
use serde_json::{Value, json};
use std::borrow::Cow;
use std::sync::Arc;

/// How the interactive channel switches panels.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum CodeGroupMode {
    /// Radio inputs, no script.
    #[default]
    Css,
    /// Tab roles; a script switches the panels.
    Aria,
}

/// What a [`Highlighter`] is called with.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct HighlightRequest<'a> {
    /// The code of the panel, without its final line feeds.
    pub code: &'a str,
    /// The language word of the fence, when it has one.
    pub language: Option<&'a str>,
}

/// Replaces the core code block HTML of a code group panel; `None` keeps
/// the core code block.
#[derive(Clone)]
pub struct Highlighter(Arc<HighlightFn>);

/// The host function of a [`Highlighter`].
pub type HighlightFn = dyn Fn(&HighlightRequest<'_>) -> Option<String> + Send + Sync;

impl Highlighter {
    /// The highlighter of a host function.
    pub fn new(
        call: impl Fn(&HighlightRequest<'_>) -> Option<String> + Send + Sync + 'static,
    ) -> Self {
        Self(Arc::new(call))
    }

    pub(crate) fn call(&self, request: &HighlightRequest<'_>) -> Option<String> {
        if is_away() {
            let (call, code) = (Arc::clone(&self.0), request.code.to_string());
            let language = request.language.map(str::to_string);
            return on_caller(move || {
                call(&HighlightRequest {
                    code: &code,
                    language: language.as_deref(),
                })
            });
        }
        (self.0)(request)
    }
}

impl std::fmt::Debug for Highlighter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Highlighter(..)")
    }
}

/// The options of [`code_group`].
#[derive(Clone, Default)]
#[non_exhaustive]
pub struct CodeGroupOptions {
    /// The output mode selected by this extension.
    pub mode: CodeGroupMode,
    /// The CSS class of the group wrapper.
    pub wrapper_class: Option<String>,
    /// The CSS class of each group panel.
    pub panel_class: Option<String>,
    /// The CSS class of each panel label.
    pub label_class: Option<String>,
    /// The CSS class of the selector control.
    pub radio_class: Option<String>,
    /// The prefix of the generated ids; default `codegroup`.
    pub id_prefix: Option<String>,
    /// The name of the group; default the `codeGroup` label (C2-H-125).
    pub group_label: Option<String>,
    /// The optional source highlighter.
    pub highlighter: Option<Highlighter>,
}

const NAME: &str = "carve.codeGroup";

struct Look {
    mode: CodeGroupMode,
    wrapper: String,
    panel: String,
    label: String,
    radio: String,
    prefix: String,
    group_label: Option<String>,
    highlighter: Option<Highlighter>,
}

/// The code block and the node a transform left in its place.
struct Panel<'a> {
    block: Cow<'a, owned::CodeBlock>,
    node: &'a Node,
    label: String,
    selected: bool,
}

fn code_of(node: &Node) -> Option<Cow<'_, owned::CodeBlock>> {
    match node {
        Node::CodeBlock(code) => Some(Cow::Borrowed(code)),
        Node::BlockExtension(extension) => {
            let [Node::CodeBlock(code)] = extension.fallback.as_slice() else {
                return None;
            };
            let mut code = (**code).clone();
            if let Some(attrs) = &extension.attrs {
                code.attrs = Some(attrs.clone());
            }
            if extension.lang.is_some() {
                code.lang.clone_from(&extension.lang);
            }
            if extension.dir.is_some() {
                code.dir.clone_from(&extension.dir);
            }
            Some(Cow::Owned(code))
        }
        _ => None,
    }
}

fn selected(attrs: Option<&owned::Attrs>) -> bool {
    attrs.is_some_and(|attrs| attrs.key_values.iter().any(|(key, _)| key == "selected"))
}

/// The ends of the ids a group of `count` panels writes for each of `parts`, behind its bare name.
fn suffixes(parts: &[&str], count: usize) -> Vec<String> {
    let mut ends = vec![String::new()];
    for part in parts {
        ends.extend((1..=count).map(|n| format!("-{part}-{n}")));
    }
    ends
}

fn panels<'a>(node: &'a owned::BlockExtension, cx: &RenderContext<'_>) -> Vec<Panel<'a>> {
    let mut out = Vec::new();
    for child in node.slot("panels").into_iter().flat_map(|slot| slot.iter()) {
        let Some(block) = code_of(child) else {
            continue;
        };
        let title = block
            .title
            .as_ref()
            .map_or_else(String::new, |title| cx.plain_text(title).trim().to_string());
        let group = block.group_label.as_deref().map_or("", str::trim);
        let syntax = block.syntax.as_deref().unwrap_or("");
        let label = [group, title.as_str(), syntax]
            .into_iter()
            .find(|name| !name.is_empty())
            .map_or_else(|| format!("Code {}", out.len() + 1), str::to_string);
        out.push(Panel {
            block,
            node: child,
            label,
            selected: false,
        });
    }
    let marked = out
        .iter()
        .position(|panel| selected(panel.block.attrs.as_deref()))
        .unwrap_or(0);
    if let Some(panel) = out.get_mut(marked) {
        panel.selected = true;
    }
    out
}

fn without_selected(node: &Node) -> Node {
    let mut out = node.clone();
    let attrs = match &mut out {
        Node::CodeBlock(code) => code.attrs.as_deref_mut(),
        Node::BlockExtension(extension) => extension.attrs.as_deref_mut(),
        _ => None,
    };
    if let Some(attrs) = attrs {
        attrs.key_values.retain(|(key, _)| key != "selected");
    }
    out
}

impl Look {
    fn name(&self, cx: &RenderContext<'_>) -> String {
        self.group_label
            .clone()
            .or_else(|| cx.label("codeGroup").map(str::to_string))
            .unwrap_or_else(|| "Code examples".to_string())
    }

    fn wrapper(
        &self,
        node: &Node,
        cx: &RenderContext<'_>,
        role: &str,
        children: Vec<Output>,
    ) -> Output {
        let attrs = node.attrs();
        let authored = |key| attrs.and_then(|attrs| attrs.get(key)).is_some();
        let mut attributes =
            super::apparatus::output_attrs(node, cx, &[self.wrapper.as_str()], &[]);
        let mut source_line = attributes
            .iter()
            .position(|attr| attr.name == "data-source-line")
            .unwrap_or(attributes.len());
        if !authored("role") {
            attributes.insert(source_line, Attribute::new("role", role));
            source_line += 1;
        }
        let name = self.name(cx);
        if !name.is_empty() && !authored("aria-label") && !authored("aria-labelledby") {
            attributes.insert(source_line, Attribute::new("aria-label", name));
        }
        Element::new("div")
            .with_attributes(attributes)
            .with_children(children)
            .into()
    }

    fn code(&self, panel: &Panel<'_>, cx: &RenderContext<'_>) -> Output {
        if let Some(highlighter) = &self.highlighter {
            let request = HighlightRequest {
                code: panel.block.value.trim_end_matches('\n'),
                language: panel.block.syntax.as_deref(),
            };
            if let Some(html) = highlighter.call(&request) {
                let raw = Output::raw(html);
                let Some(caption) = panel
                    .block
                    .caption
                    .as_ref()
                    .and_then(|caption| caption.children())
                else {
                    return raw;
                };
                let content = match caption.as_slice() {
                    [Node::Paragraph(paragraph)] => cx.inlines(&paragraph.children),
                    _ => cx.blocks(caption),
                };
                let mut attributes = cx.attributes(panel.node);
                attributes.retain(|attribute| attribute.name != "selected");
                return Element::new("figure")
                    .with_attributes(attributes)
                    .with_child(raw)
                    .with_child(Element::new("figcaption").with_child(content))
                    .into();
            }
        }
        let block = without_selected(panel.node);
        cx.blocks(std::slice::from_ref(&block))
    }

    fn css(&self, node: &Node, cx: &RenderContext<'_>) -> Result<Output, Error> {
        let Node::BlockExtension(extension) = node else {
            return Err(Error::option(
                "renderer",
                "code group needs a block extension",
            ));
        };
        let panels = panels(extension, cx);
        let group = cx.next_group_id(&self.prefix, &suffixes(&["tab"], panels.len()));
        let mut children = Vec::new();
        for (index, panel) in panels.iter().enumerate() {
            let id = format!("{group}-tab-{}", index + 1);
            let mut input = Element::new("input")
                .with_attribute("type", "radio")
                .with_attribute("name", &group)
                .with_attribute("id", &id)
                .with_attribute("class", &self.radio);
            if panel.selected {
                input = input.with_flag("checked");
            }
            children.push(input.into());
            children.push(
                Element::new("label")
                    .with_attribute("for", &id)
                    .with_attribute("class", &self.label)
                    .with_child(Output::text(&panel.label))
                    .into(),
            );
        }
        for panel in &panels {
            children.push(
                Element::new("div")
                    .with_attribute("class", &self.panel)
                    .with_attribute("role", "group")
                    .with_attribute("aria-label", &panel.label)
                    .with_child(self.code(panel, cx))
                    .into(),
            );
        }
        Ok(self.wrapper(node, cx, "group", children))
    }

    fn aria(&self, node: &Node, cx: &RenderContext<'_>) -> Result<Output, Error> {
        let Node::BlockExtension(extension) = node else {
            return Err(Error::option(
                "renderer",
                "code group needs a block extension",
            ));
        };
        let panels = panels(extension, cx);
        let group = cx.next_group_id(&self.prefix, &suffixes(&["tab", "panel"], panels.len()));
        let mut children = Vec::new();
        for (index, panel) in panels.iter().enumerate() {
            let tab = format!("{group}-tab-{}", index + 1);
            let body = format!("{group}-panel-{}", index + 1);
            let mut button = Element::new("button")
                .with_attribute("type", "button")
                .with_attribute("role", "tab")
                .with_attribute("id", &tab)
                .with_attribute("aria-selected", panel.selected.to_string())
                .with_attribute("aria-controls", &body)
                .with_attribute("class", &self.label);
            if !panel.selected {
                button = button.with_attribute("tabindex", "-1");
            }
            children.push(button.with_child(Output::text(&panel.label)).into());
        }
        for (index, panel) in panels.iter().enumerate() {
            let tab = format!("{group}-tab-{}", index + 1);
            let body = format!("{group}-panel-{}", index + 1);
            let mut section = Element::new("div")
                .with_attribute("role", "tabpanel")
                .with_attribute("id", body)
                .with_attribute("aria-labelledby", tab)
                .with_attribute("class", &self.panel);
            if !panel.selected {
                section = section.with_flag("hidden");
            }
            children.push(section.with_child(self.code(panel, cx)).into());
        }
        Ok(self.wrapper(node, cx, "tablist", children))
    }

    fn build_time(&self, node: &Node, cx: &RenderContext<'_>) -> Result<Output, Error> {
        let Node::BlockExtension(extension) = node else {
            return Err(Error::option(
                "renderer",
                "code group needs a block extension",
            ));
        };
        let children = panels(extension, cx)
            .iter()
            .map(|panel| {
                Element::new("section")
                    .with_attribute("class", &self.panel)
                    .with_child(
                        Element::new("h3")
                            .with_attribute("class", &self.label)
                            .with_child(Output::text(&panel.label)),
                    )
                    .with_child(self.code(panel, cx))
                    .into()
            })
            .collect();
        Ok(self.wrapper(node, cx, "group", children))
    }
}

struct Interactive(Arc<Look>);

impl ArenaRenderer for Interactive {
    fn render_owned(&self, node: &Node, cx: &RenderContext<'_>) -> Result<Output, Error> {
        match self.0.mode {
            CodeGroupMode::Css => self.0.css(node, cx),
            CodeGroupMode::Aria => self.0.aria(node, cx),
        }
    }
}

struct BuildTime(Arc<Look>);

impl ArenaRenderer for BuildTime {
    fn render_owned(&self, node: &Node, cx: &RenderContext<'_>) -> Result<Output, Error> {
        self.0.build_time(node, cx)
    }
}

fn claim(claim: &Claim<'_>) -> Option<Value> {
    if claim.form != Form::Div {
        return None;
    }
    let body = claim.json.get("children")?.as_array()?;
    let panels: Vec<&Value> = body
        .iter()
        .filter(|n| n.get("type").and_then(Value::as_str) != Some("comment"))
        .collect();
    // Like tabs (C2-X-040): other blocks keep the div, so no authored content is dropped.
    if panels.is_empty()
        || !panels
            .iter()
            .all(|n| n.get("type").and_then(Value::as_str) == Some("code_block"))
    {
        return None;
    }
    Some(json!({
        "type": "block_extension",
        "name": NAME,
        "version": "1",
        "children": [],
        "slots": {"panels": panels},
        "fallback": body,
    }))
}

fn claim_typed<'a>(
    _name: &str,
    node: &mut crate::ast::Node<'a>,
    _arena: &'a crate::Arena,
) -> Option<Made<'a>> {
    use crate::ast::Node;
    let Node::Div(div) = node else {
        return None;
    };
    let panels: Vec<&Node<'_>> = div
        .children
        .iter()
        .filter(|n| !matches!(n, Node::Comment(_)))
        .collect();
    if panels.is_empty() || !panels.iter().all(|n| matches!(n, Node::CodeBlock(_))) {
        return None;
    }
    let panels: crate::ast::owned::Children = panels.into_iter().map(Node::owned).collect();
    Some(Made {
        props: None,
        payload: None,
        slots: Some(std::iter::once(("panels", panels)).collect()),
        fallback: std::mem::take(&mut div.children),
    })
}

/// `::: code-group` of code blocks as one switcher with a panel per block.
#[must_use]
pub fn code_group(options: CodeGroupOptions) -> Bundle {
    let look = Arc::new(Look {
        mode: options.mode,
        wrapper: options.wrapper_class.unwrap_or_else(|| "code-group".into()),
        panel: options
            .panel_class
            .unwrap_or_else(|| "code-group-panel".into()),
        label: options
            .label_class
            .unwrap_or_else(|| "code-group-label".into()),
        radio: options
            .radio_class
            .unwrap_or_else(|| "code-group-radio".into()),
        prefix: options.id_prefix.unwrap_or_else(|| "codegroup".into()),
        group_label: options.group_label,
        highlighter: options.highlighter,
    });
    let trusted_raw = look.highlighter.is_some();
    Bundle {
        extensions: vec![Extension {
            trusted_raw,
            declaration: declaration(NAME, &["panels"]),
            renderers: vec![
                (Channel::Interactive, Box::new(Interactive(look.clone()))),
                (Channel::BuildTime, Box::new(BuildTime(look))),
            ],
            transform: None,
        }],
        host: super::HostFields::default(),
        matchers: vec![Matcher {
            extension: NAME.into(),
            form: Form::Div,
            name: "code-group".into(),
            claimer: super::ClaimerSlot::Typed(super::TypedEngine(
                claim,
                super::Typed(claim_typed),
            )),
        }],
    }
}
