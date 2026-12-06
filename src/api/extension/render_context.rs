//! Context helpers supplied to typed extension render callbacks.

use std::borrow::Cow;

use super::{Error, Host, Options, Value};
use crate::api::ast::{ArenaNode, Node};
use crate::options::Mode;

mod sealed {
    pub trait Sealed {}
}

/// Typed nodes a [`RenderContext`] helper renders: the borrowed nodes of the
/// node a renderer receives, or owned nodes such as a decoded slot.
pub trait RenderNodes: sealed::Sealed {
    #[doc(hidden)]
    fn owned_nodes(&self) -> Cow<'_, [Node]>;
}

impl sealed::Sealed for [ArenaNode<'_>] {}
impl RenderNodes for [ArenaNode<'_>] {
    fn owned_nodes(&self) -> Cow<'_, [Node]> {
        Cow::Owned(self.iter().map(ArenaNode::owned).collect())
    }
}

impl sealed::Sealed for [Node] {}
impl RenderNodes for [Node] {
    fn owned_nodes(&self) -> Cow<'_, [Node]> {
        Cow::Borrowed(self)
    }
}

/// What a renderer receives beside the node (C2-X-033).
pub struct RenderContext<'a> {
    pub(super) host: &'a Host<'a>,
    /// Whether the node is a block extension.
    pub block: bool,
    pub(super) depth: usize,
    /// The core figure of a claimed fence already surrounds this renderer.
    pub captioned: bool,
}

impl RenderContext<'_> {
    /// The render options of the call, `mode`, `profile` and `urlPolicy`
    /// among them.
    #[must_use]
    pub fn options(&self) -> &Options {
        self.host.opts
    }

    /// The indentation level of the node's block, in two-space units
    /// (C2-H-042): a renderer that writes several lines indents the lines
    /// after the first by it.
    #[must_use]
    pub fn block_depth(&self) -> usize {
        self.depth
    }

    /// The render mode (C2-H-122).
    #[must_use]
    pub fn mode(&self) -> Mode {
        self.host.opts.mode
    }

    /// Escapes text for an element body.
    #[must_use]
    pub fn escape(&self, text: &str) -> String {
        crate::html::esc::text_str(text)
    }

    /// Escapes text for a double-quoted attribute value.
    #[must_use]
    pub fn escape_attribute(&self, text: &str) -> String {
        let mut out = String::new();
        crate::html::esc::attr(text, &mut out);
        out
    }

    /// Escape an emitted attribute after the C2-H-223 identifier mapping.
    #[must_use]
    pub fn attribute(&self, name: &str, value: &str, element: Option<&str>) -> String {
        crate::html::attrs::escaped(&self.host.opts.id_prefix, name, value, element)
    }

    /// The HTML of a list of block nodes, such as a block slot, written with
    /// the options and renderers of the call.
    #[must_use]
    pub fn render_blocks<N: RenderNodes + ?Sized>(&self, nodes: &N) -> String {
        self.host.render_nodes(&nodes.owned_nodes())
    }

    /// The nodes of slot `name` of an extension node, `None` when the node
    /// is no extension or has no such slot.
    ///
    /// # Errors
    ///
    /// [`Error::Option`] for a slot value that holds no list of nodes.
    pub fn slot(&self, node: &ArenaNode<'_>, name: &str) -> Result<Option<Vec<Node>>, Error> {
        let slots = match node {
            ArenaNode::BlockExtension(extension) => extension.slots,
            ArenaNode::InlineExtension(extension) => extension.slots,
            _ => None,
        };
        slots
            .and_then(|slots| slots.get(name))
            .map(|value| {
                serde::Deserialize::deserialize(value)
                    .map_err(|e: serde_json::Error| Error::option("slots", e.to_string()))
            })
            .transpose()
    }

    /// The standard renderers' form of [`RenderContext::render_blocks`] over
    /// interchange values.
    pub(crate) fn render_blocks_json(&self, nodes: &Value) -> Result<String, Error> {
        self.host.render_list(nodes)
    }

    /// [`RenderContext::render_blocks_json`] as the body of a container at
    /// `depth`: every line indented by it, no top-level sections.
    pub(crate) fn render_blocks_at(&self, nodes: &Value, depth: usize) -> Result<String, Error> {
        let children: Vec<crate::ast::owned::Node> = serde::Deserialize::deserialize(nodes)
            .map_err(|e: serde_json::Error| Error::option("nodes", e.to_string()))?;
        Ok(self.host.render_nodes_at(&children, Some(depth)))
    }

    /// [`RenderContext::render_blocks_json`] of one block node.
    pub(crate) fn render_block(&self, node: &Value) -> Result<String, Error> {
        let node: crate::ast::owned::Node = serde::Deserialize::deserialize(node)
            .map_err(|e: serde_json::Error| Error::option("nodes", e.to_string()))?;
        Ok(self.host.render_nodes(&[node]))
    }

    /// The plain text of inline nodes, as an accessible name reads it.
    #[must_use]
    pub fn plain_text<N: RenderNodes + ?Sized>(&self, nodes: &N) -> String {
        let mut out = String::new();
        crate::api::standard::owned_plain_text(&nodes.owned_nodes(), &mut out, 0);
        out
    }

    /// The `labels` render option (C2-H-125).
    #[must_use]
    pub fn label(&self, key: &str) -> Option<&str> {
        self.host.opts.labels.get(key).map(String::as_str)
    }

    /// A control id of the form `{prefix}-{n}` that no authored id, generated
    /// heading id or earlier control id of the render takes (C2-X-048).
    #[must_use]
    pub fn next_id(&self, prefix: &str) -> String {
        self.host.next_id(prefix)
    }

    /// C2-X-033: the attribute list of the element of `node` (its `attrs`
    /// and, for a block under `sourceLines`, its source line), written as
    /// every core element writes it: ` id="..." class="..." ...`.
    #[must_use]
    pub fn attributes(&self, node: &ArenaNode<'_>) -> String {
        use crate::html::attrs::{El, Filter};
        let mut element = El::new(node.attrs(), None);
        if self.block && self.host.opts.source_lines {
            element.source_line = node.pos().map(|pos| pos.start_line);
        }
        element.write(Filter {
            roundtrip: self.host.opts.roundtrip,
            policy: Some(&self.host.opts.url_policy),
            id_prefix: &self.host.opts.id_prefix,
        })
    }

    /// [`RenderContext::attributes`] of an interchange value.
    pub(crate) fn attributes_json(&self, node: &Value) -> String {
        self.attributes_styled_on(node, Vec::new(), None)
    }

    /// Node attributes on an element eligible for a named `name` property.
    pub(crate) fn attributes_on(&self, node: &Value, element: &'static str) -> String {
        self.attributes_styled_on(node, Vec::new(), Some(element))
    }

    /// [`RenderContext::attributes`] with `style_after` declarations that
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
            .and_then(|value| serde_json::from_value(value.clone()).ok());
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
            roundtrip: self.host.opts.roundtrip,
            policy: Some(&self.host.opts.url_policy),
            id_prefix: &self.host.opts.id_prefix,
        })
    }

    /// [`RenderContext::attributes`] of typed attribute parts and the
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
            roundtrip: self.host.opts.roundtrip,
            policy: Some(&self.host.opts.url_policy),
            id_prefix: &self.host.opts.id_prefix,
        })
    }

    /// The HTML of a list of inline nodes, such as an inline slot.
    #[must_use]
    pub fn render_inlines<N: RenderNodes + ?Sized>(&self, nodes: &N) -> String {
        let paragraph = Node::Paragraph(Box::new(crate::ast::owned::Paragraph {
            children: nodes.owned_nodes().iter().cloned().collect(),
            ..Default::default()
        }));
        let html = self.host.render_nodes(&[paragraph]);
        html.strip_prefix("<p>")
            .and_then(|h| h.strip_suffix("</p>"))
            .map_or(html.clone(), str::to_string)
    }

    /// [`RenderContext::render_inlines`] over interchange values.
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
