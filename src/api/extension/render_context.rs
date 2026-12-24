//! Context helpers supplied to typed extension render callbacks.

use std::borrow::Cow;

use super::{Attribute, Content, Host, Output, RenderOptions};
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
        // C2-H-013: emit the language part before filtering authored keys.
        let lang = match node {
            Node::InlineExtension(ext) => ext.lang.as_deref(),
            Node::BlockExtension(ext) => ext.lang.as_deref(),
            _ => None,
        };
        authored_pairs(
            node.attrs(),
            (lang, None),
            source_line.is_some(),
            &mut pairs,
        );
        if let Some(line) = source_line {
            pairs.push(Attribute::new("data-source-line", line.to_string()));
        }
        pairs
    }

    /// Authored attributes without the block's generated source line.
    pub(crate) fn authored_attributes(node: &crate::ast::Node<'_>) -> Vec<Attribute> {
        use crate::ast::Node;
        let mut pairs = Vec::new();
        let lang = match node {
            Node::InlineExtension(ext) => ext.lang,
            Node::BlockExtension(ext) => ext.lang,
            _ => None,
        };
        let attrs = node.attrs().map(crate::ast::Attrs::owned);
        authored_pairs(attrs.as_ref(), (lang, None), false, &mut pairs);
        pairs
    }

    /// C2-X-035: the attributes of the element around the fallback of an inline extension
    /// that a renderer writes. An empty list adds no element.
    pub(crate) fn fallback_attributes(node: &crate::ast::owned::InlineExtension) -> Vec<Attribute> {
        let mut pairs = Vec::new();
        let language = (
            node.lang.as_deref(),
            node.dir.as_deref().map(|dir| dir.as_str()),
        );
        authored_pairs(node.attrs.as_deref(), language, false, &mut pairs);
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
    pub fn labels(&self) -> &crate::labels::Labels {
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
    pub(crate) fn options(&self) -> &RenderOptions {
        self.host.opts
    }

    pub(crate) fn label(&self, key: &str) -> Option<&str> {
        self.host.opts.labels.get(key)
    }
}

/// The authored id, classes and keys of an element as core writer pairs.
fn authored_pairs(
    attrs: Option<&crate::ast::owned::Attrs>,
    (lang, dir): (Option<&str>, Option<&str>),
    source_line: bool,
    pairs: &mut Vec<Attribute>,
) {
    use crate::html::{attrs::RESERVED, url};
    if let Some(attrs) = attrs {
        identity(attrs, pairs);
    }
    if let Some(lang) = lang {
        pairs.push(Attribute::new("lang", url::filter_value("lang", lang)));
    }
    if let Some(dir) = dir {
        pairs.push(Attribute::new("dir", url::filter_value("dir", dir)));
    }
    let Some(attrs) = attrs else { return };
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

fn identity(attrs: &crate::ast::owned::Attrs, pairs: &mut Vec<Attribute>) {
    use crate::html::url;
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
}
