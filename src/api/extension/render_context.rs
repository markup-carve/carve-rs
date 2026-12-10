//! Context helpers supplied to typed extension render callbacks.

use std::borrow::Cow;

use std::collections::BTreeMap;

use super::{Attribute, Content, Error, Host, Options, Output, Value};
use crate::api::ast::Node;
use crate::options::{Mode, Profile, UrlPolicy};

mod sealed {
    pub trait Sealed {}
}

/// Typed nodes a [`RenderContext`] helper renders: the children of the node
/// a renderer receives, or nodes such as a decoded slot.
pub trait RenderNodes: sealed::Sealed {
    #[doc(hidden)]
    fn owned_nodes(&self) -> Cow<'_, [Node]>;
}

impl sealed::Sealed for [Node] {}
impl RenderNodes for [Node] {
    fn owned_nodes(&self) -> Cow<'_, [Node]> {
        Cow::Borrowed(self)
    }
}

impl sealed::Sealed for crate::api::ast::Children {}
impl RenderNodes for crate::api::ast::Children {
    fn owned_nodes(&self) -> Cow<'_, [Node]> {
        Cow::Borrowed(self.as_slice())
    }
}

/// What a renderer receives beside the node: the render host of C2-X-033,
/// with these members and no others.
pub struct RenderContext<'a> {
    pub(super) host: &'a Host<'a>,
    pub(crate) block: bool,
    pub(super) depth: usize,
    pub(crate) captioned: bool,
}

impl RenderContext<'_> {
    /// The blocks, as the core writes them: content output (C2-X-083).
    #[must_use]
    pub fn blocks<N: RenderNodes + ?Sized>(&self, nodes: &N) -> Output {
        Output::Content(Content::blocks(nodes.owned_nodes().into_owned(), None))
    }

    /// The blocks as the body of a container at `depth` (C2-H-042): every
    /// line as the core writes it there.
    #[must_use]
    pub fn blocks_at<N: RenderNodes + ?Sized>(&self, nodes: &N, depth: usize) -> Output {
        Output::Content(Content::blocks(
            nodes.owned_nodes().into_owned(),
            Some(depth),
        ))
    }

    /// The inlines, as the core writes them: content output (C2-X-083).
    #[must_use]
    pub fn inlines<N: RenderNodes + ?Sized>(&self, nodes: &N) -> Output {
        Output::Content(Content::inlines(nodes.owned_nodes().into_owned()))
    }

    /// The plain text of inline nodes, as an accessible name reads it.
    #[must_use]
    pub fn plain_text<N: RenderNodes + ?Sized>(&self, nodes: &N) -> String {
        let mut out = String::new();
        crate::api::standard::owned_plain_text(&nodes.owned_nodes(), &mut out, 0);
        out
    }

    /// C2-X-033: the attributes of an element for `node` (its `attrs` and,
    /// for a block under `sourceLines`, its source line), in core writer
    /// order, as pairs to put on an [`Element`](super::Element). The host
    /// filters and maps them when it writes the output (C2-X-085).
    #[must_use]
    pub fn attributes(&self, node: &Node) -> Vec<Attribute> {
        let mut pairs: Vec<Attribute> = Vec::new();
        let source_line = (self.block && self.host.opts.source_lines)
            .then(|| node.pos().map(|pos| pos.start_line))
            .flatten();
        if let Some(attrs) = node.attrs() {
            authored_pairs(attrs, source_line.is_some(), &mut pairs);
        }
        if let Some(line) = source_line {
            pairs.push(Attribute::new("data-source-line", line.to_string()));
        }
        pairs
    }

    /// A control id of the form `{prefix}-{n}` that no authored id, generated
    /// heading id or earlier control id of the render takes (C2-X-048). The
    /// host maps `idPrefix` when it writes the id.
    #[must_use]
    pub fn next_id(&self, prefix: &str) -> String {
        self.host.next_id(prefix)
    }

    /// The `labels` render option (C2-H-125).
    #[must_use]
    pub fn labels(&self) -> &BTreeMap<String, String> {
        &self.host.opts.labels
    }

    /// The render profile (C2-H-140).
    #[must_use]
    pub fn profile(&self) -> Profile {
        self.host.opts.profile
    }

    /// The URL policy of the render (C2-H-160).
    #[must_use]
    pub fn url_policy(&self) -> &UrlPolicy {
        &self.host.opts.url_policy
    }

    /// The render mode (C2-H-122).
    #[must_use]
    pub fn mode(&self) -> Mode {
        self.host.opts.mode
    }

    /// Whether blocks carry their source line (C2-H-016).
    #[must_use]
    pub fn source_lines(&self) -> bool {
        self.host.opts.source_lines
    }

    /// The indentation level of the node's block, in two-space units
    /// (C2-H-042).
    #[must_use]
    pub const fn block_depth(&self) -> usize {
        self.depth
    }

    /// C2-X-082: the host writes the output inside the `<figure>` of the
    /// caption of the claimed fence.
    #[must_use]
    pub const fn captioned(&self) -> bool {
        self.captioned
    }

    /// The render options of the call.
    pub(crate) fn options(&self) -> &Options {
        self.host.opts
    }

    /// An escaped attribute after the C2-H-223 identifier mapping.
    pub(crate) fn attribute(&self, name: &str, value: &str, element: Option<&str>) -> String {
        crate::html::attrs::escaped(&self.host.opts.id_prefix, name, value, element)
    }

    pub(crate) fn label(&self, key: &str) -> Option<&str> {
        self.host.opts.labels.get(key).map(String::as_str)
    }

    /// The standard renderers' block HTML of interchange values.
    pub(crate) fn render_blocks_json(&self, nodes: &Value) -> Result<String, Error> {
        self.host.render_list(nodes)
    }

    /// The standard renderers' block HTML as the body of a container at
    /// `depth`: every line indented by it, no top-level sections.
    pub(crate) fn render_blocks_at(&self, nodes: &Value, depth: usize) -> Result<String, Error> {
        let children: Vec<crate::ast::owned::Node> = crate::ast::owned::Wire::de(nodes)
            .map_err(|e: serde_json::Error| Error::option("nodes", e.to_string()))?;
        Ok(self.host.render_nodes_at(&children, Some(depth)))
    }

    /// The standard renderers' block HTML of one block node.
    pub(crate) fn render_block(&self, node: &Value) -> Result<String, Error> {
        let node: crate::ast::owned::Node = crate::ast::owned::Wire::de(node)
            .map_err(|e: serde_json::Error| Error::option("nodes", e.to_string()))?;
        Ok(self.host.render_nodes(&[node]))
    }

    /// The written attribute list of an interchange value.
    pub(crate) fn attributes_json(&self, node: &Value) -> String {
        self.attributes_styled_on(node, Vec::new(), None)
    }

    /// Node attributes on an element eligible for a named `name` property.
    pub(crate) fn attributes_on(&self, node: &Value, element: &'static str) -> String {
        self.attributes_styled_on(node, Vec::new(), Some(element))
    }

    /// The written attribute list with `style_after` declarations that
    /// follow an authored `style` in its value (C2-H-057).
    pub(crate) fn attributes_styled(&self, node: &Value, style_after: Vec<String>) -> String {
        self.attributes_styled_on(node, style_after, None)
    }

    fn attributes_styled_on(
        &self,
        node: &Value,
        style_after: Vec<String>,
        tag: Option<&'static str>,
    ) -> String {
        use crate::html::attrs::{El, Filter};
        let attrs: Option<crate::ast::owned::Attrs> = node
            .get("attrs")
            .and_then(|value| crate::ast::owned::from_value(value.clone()).ok());
        let classes: Vec<&str> = attrs.as_ref().map_or(Vec::new(), |a| {
            a.classes.iter().map(String::as_str).collect()
        });
        let keys: Vec<(&str, &str)> = attrs.as_ref().map_or(Vec::new(), |a| {
            a.key_values
                .iter()
                .map(|(k, v)| (k.as_str(), v.as_str()))
                .collect()
        });
        let borrowed = attrs.as_ref().map(|a| crate::ast::Attrs {
            id: a.id.as_deref(),
            classes: &classes,
            key_values: &keys,
        });
        let mut element = El::new(borrowed.as_ref(), None);
        element.element = tag;
        if self.block && self.host.opts.source_lines {
            element.source_line = node
                .pointer("/pos/startLine")
                .and_then(Value::as_u64)
                .and_then(|n| u32::try_from(n).ok());
        }
        element.style_after = style_after;
        element.write(Filter {
            policy: Some(&self.host.opts.url_policy),
            id_prefix: &self.host.opts.id_prefix,
        })
    }

    /// The written attribute list of typed attribute parts and the
    /// position of the node.
    pub(crate) fn write_parts(
        &self,
        parts: &crate::api::extensions::Parts<'_>,
        pos: Option<&crate::ast::Pos>,
    ) -> String {
        use crate::html::attrs::{El, Filter};
        let attrs = crate::ast::Attrs {
            id: parts.id,
            classes: &parts.classes,
            key_values: &parts.key_values,
        };
        let mut element = El::new((!attrs.is_empty()).then_some(&attrs), None);
        if self.block && self.host.opts.source_lines {
            element.source_line = pos.map(|p| p.start_line);
        }
        element.write(Filter {
            policy: Some(&self.host.opts.url_policy),
            id_prefix: &self.host.opts.id_prefix,
        })
    }

    /// The standard renderers' inline HTML of typed nodes.
    pub(crate) fn render_inline_nodes(&self, nodes: &[crate::ast::Node<'_>]) -> String {
        let paragraph = Node::Paragraph(Box::new(crate::ast::owned::Paragraph {
            children: nodes.iter().map(crate::ast::Node::owned).collect(),
            ..Default::default()
        }));
        let html = self.host.render_nodes(&[paragraph]);
        html.strip_prefix("<p>")
            .and_then(|h| h.strip_suffix("</p>"))
            .map_or_else(|| html.clone(), str::to_string)
    }

    /// The standard renderers' inline HTML of interchange values.
    pub(crate) fn render_inlines_json(&self, nodes: &Value) -> Result<String, Error> {
        let paragraph = Value::Array(vec![serde_json::json!({
            "type": "paragraph",
            "children": nodes,
        })]);
        let html = self.host.render_list(&paragraph)?;
        Ok(html
            .strip_prefix("<p>")
            .and_then(|h| h.strip_suffix("</p>"))
            .map_or(html.clone(), str::to_string))
    }
}

/// Escapes text for a double-quoted attribute value.
pub(crate) fn escape_attribute(text: &str) -> String {
    let mut out = String::new();
    crate::html::esc::attr(text, &mut out);
    out
}

/// The authored id, classes and keys of an element as core writer pairs.
fn authored_pairs(attrs: &crate::ast::owned::Attrs, source_line: bool, pairs: &mut Vec<Attribute>) {
    use crate::html::{attrs::RESERVED, url};
    if let Some(id) = attrs.id.as_deref() {
        pairs.push(Attribute::new("id", id));
    }
    let mut classes: Vec<&str> = Vec::new();
    for class in attrs.classes.iter().map(String::as_str) {
        if !url::value_fails(class) && !classes.contains(&class) {
            classes.push(class);
        }
    }
    if !classes.is_empty() {
        pairs.push(Attribute::new("class", classes.join(" ")));
    }
    for (key, value) in &attrs.key_values {
        let (key, value) = (key.as_str(), value.as_str());
        let skipped = url::dropped_name(key)
            || RESERVED.iter().any(|r| r.eq_ignore_ascii_case(key))
            || (source_line && key.eq_ignore_ascii_case("data-source-line"))
            || pairs.iter().any(|p| p.name.eq_ignore_ascii_case(key));
        if skipped {
            continue;
        }
        // C2-H-161: URL and style values reach the host's filter as authored,
        // so a denial is reported where it is blanked.
        let value = if crate::html::ext_output::filtered_by_host(key) {
            value
        } else {
            url::filter_value(key, value)
        };
        pairs.push(Attribute::new(key, value));
    }
}
