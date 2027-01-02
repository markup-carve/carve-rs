//! Context helpers supplied to typed extension render callbacks.

use std::borrow::Cow;
use std::cell::{OnceCell, RefCell};
use std::sync::Arc;

use super::{Attribute, Content, Output, RenderOptions};
use crate::api::ast::Node;
use crate::api::deep_view::over_nodes;
use crate::api::standard::UsedIds;
use crate::html::ext_output::Taken;
use crate::html::reserved;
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

fn copied<N: RenderNodes + ?Sized>(nodes: &N) -> Vec<Node> {
    let nodes = nodes.owned_nodes();
    over_nodes(&nodes, || nodes.to_vec())
}

/// What the renderers of one render share.
pub(super) struct CallState<'a> {
    opts: &'a RenderOptions,
    /// Read from the resolved view on the first control id the render takes.
    pub(super) ids: RefCell<Option<UsedIds>>,
    used_ids: &'a dyn Fn() -> UsedIds,
    /// The copy of `opts` that the thread of the host reads.
    sent_opts: OnceCell<Arc<RenderOptions>>,
    /// The nodes with a reserved key whose attributes a renderer read.
    carriers: RefCell<Vec<Taken>>,
}

/// What a call on the thread of the host hands back.
pub(super) struct Received {
    ids: Option<UsedIds>,
    carriers: Vec<Taken>,
}

impl<'a> CallState<'a> {
    pub(super) fn new(
        opts: &'a RenderOptions,
        ids: Option<UsedIds>,
        used_ids: &'a dyn Fn() -> UsedIds,
    ) -> Self {
        Self {
            opts,
            ids: RefCell::new(ids),
            used_ids,
            sent_opts: OnceCell::new(),
            carriers: RefCell::default(),
        }
    }

    pub(super) fn receive(&self, received: Received) {
        self.ids.replace(received.ids);
        self.carriers.borrow_mut().extend(received.carriers);
    }

    /// The nodes read since the last call.
    pub(super) fn take_carriers(&self) -> Vec<Taken> {
        self.carriers.take()
    }

    fn next_id(&self, prefix: &str) -> String {
        let mut ids = self.ids.borrow_mut();
        ids.get_or_insert_with(self.used_ids).next(prefix)
    }

    fn next_group_id(&self, prefix: &str, suffixes: &[String]) -> String {
        let mut ids = self.ids.borrow_mut();
        ids.get_or_insert_with(self.used_ids)
            .next_group(prefix, suffixes)
    }

    pub(super) fn next_tabs_id(&self, count: usize, aria: bool) -> String {
        let mut ids = self.ids.borrow_mut();
        ids.get_or_insert_with(self.used_ids).next_tabs(count, aria)
    }
}

/// A [`RenderContext`] on its way to the thread of the host. It takes the ids along, which come back with the output.
pub(super) struct SentContext {
    opts: Arc<RenderOptions>,
    ids: UsedIds,
    block: bool,
    depth: usize,
    captioned: bool,
}

impl SentContext {
    pub(super) fn with<T>(self, run: impl FnOnce(&RenderContext<'_>) -> T) -> (T, Received) {
        let call = CallState::new(&self.opts, Some(self.ids), &UsedIds::default);
        let out = run(&RenderContext {
            call: &call,
            block: self.block,
            depth: self.depth,
            captioned: self.captioned,
        });
        let received = Received {
            ids: call.ids.into_inner(),
            carriers: call.carriers.into_inner(),
        };
        (out, received)
    }
}

/// What a renderer receives beside the node: the render host of C2-X-033,
/// with these members and no others.
pub struct RenderContext<'a> {
    pub(super) call: &'a CallState<'a>,
    pub(crate) block: bool,
    pub(super) depth: usize,
    pub(crate) captioned: bool,
}

impl RenderContext<'_> {
    pub(super) fn send(&self) -> SentContext {
        let call = self.call;
        let opts = call.sent_opts.get_or_init(|| Arc::new(call.opts.clone()));
        SentContext {
            opts: Arc::clone(opts),
            ids: call.ids.take().unwrap_or_else(call.used_ids),
            block: self.block,
            depth: self.depth,
            captioned: self.captioned,
        }
    }

    /// The blocks, as the core writes them: content output (C2-X-083).
    #[must_use]
    pub fn blocks<N: RenderNodes + ?Sized>(&self, nodes: &N) -> Output {
        Output::Content(Content::blocks(copied(nodes), None))
    }

    /// The blocks as the body of a container at `depth` (C2-H-042): every
    /// line as the core writes it there.
    #[must_use]
    pub fn blocks_at<N: RenderNodes + ?Sized>(&self, nodes: &N, depth: usize) -> Output {
        Output::Content(Content::blocks(copied(nodes), Some(depth)))
    }

    /// The inlines, as the core writes them: content output (C2-X-083).
    #[must_use]
    pub fn inlines<N: RenderNodes + ?Sized>(&self, nodes: &N) -> Output {
        Output::Content(Content::inlines(copied(nodes)))
    }

    /// The plain text of inline nodes, as an accessible name reads it.
    #[must_use]
    pub fn plain_text<N: RenderNodes + ?Sized>(&self, nodes: &N) -> String {
        let nodes = nodes.owned_nodes();
        over_nodes(&nodes, || {
            let mut out = String::new();
            crate::api::standard::owned_plain_text(&nodes, &mut out, 0);
            out
        })
    }

    /// C2-X-033: the attributes of an element for `node` (its `attrs` and,
    /// for a block under `sourceLines`, its source line), in core writer
    /// order, as pairs to put on an [`Element`](super::Element). The host
    /// filters and maps them when it writes the output (C2-X-085).
    #[must_use]
    pub fn attributes(&self, node: &Node) -> Vec<Attribute> {
        let mut pairs: Vec<Attribute> = Vec::new();
        let keys = node.attrs().map_or(&[][..], |attrs| &attrs.key_values);
        if keys.iter().any(|(key, _)| reserved(key)) {
            let taken = Taken::Copy {
                at: std::ptr::from_ref(node).addr(),
                keys: keys.to_vec(),
                number: None,
            };
            self.call.carriers.borrow_mut().push(taken);
        }
        let source_line = (self.block && self.call.opts.source_lines)
            .then(|| node.pos().map(|pos| pos.start_line))
            .flatten();
        // C2-H-013: emit the language and direction before filtering authored keys.
        let lang = match node {
            Node::InlineExtension(ext) => ext.lang.as_deref(),
            Node::BlockExtension(ext) => ext.lang.as_deref(),
            _ => None,
        };
        authored_pairs(
            node.attrs(),
            (lang, node.dir()),
            source_line.is_some(),
            &mut pairs,
        );
        if let Some(line) = source_line {
            pairs.push(Attribute::new("data-source-line", line.to_string()));
        }
        pairs
    }

    /// Numbers the nodes read in `node`, which the renderer got.
    pub(super) fn number_copies(&self, node: &Node) {
        crate::html::number_copies(node, &mut self.call.carriers.borrow_mut());
    }

    /// Names the nodes read in `node`, a copy, by their numbers in it.
    pub(super) fn number_carriers(&self, node: &crate::ast::Node<'_>) {
        let taken = self.call.carriers.take();
        let taken = crate::html::carriers_by_number(node, taken);
        self.call.carriers.replace(taken);
    }

    /// Authored attributes without the block's generated source line.
    pub(crate) fn authored_attributes(&self, node: &crate::ast::Node<'_>) -> Vec<Attribute> {
        use crate::ast::Node;
        let mut pairs = Vec::new();
        let lang = match node {
            Node::InlineExtension(ext) => ext.lang,
            Node::BlockExtension(ext) => ext.lang,
            Node::ListItem(item) => item.lang,
            _ => None,
        };
        let keys = node.attrs().map_or(&[][..], |attrs| attrs.key_values);
        if keys.iter().any(|(key, _)| reserved(key)) {
            let taken = Taken::Node(crate::resolve::order::addr(node));
            self.call.carriers.borrow_mut().push(taken);
        }
        let attrs = node.attrs().map(crate::ast::Attrs::owned);
        authored_pairs(attrs.as_ref(), (lang, node.dir()), false, &mut pairs);
        pairs
    }

    /// A control id of the form `{prefix}-{n}` that no authored id, generated
    /// heading id or earlier control id of the render takes (C2-X-048). The
    /// host maps `idPrefix` when it writes the id.
    #[must_use]
    pub fn next_id(&self, prefix: &str) -> String {
        self.call.next_id(prefix)
    }

    /// The next group id of a standard scheme that writes the ids with `suffixes`; each scheme has
    /// its own count (C2-X-048).
    pub(crate) fn next_group_id(&self, prefix: &str, suffixes: &[String]) -> String {
        self.call.next_group_id(prefix, suffixes)
    }

    /// The `labels` render option (C2-H-125).
    #[must_use]
    pub fn labels(&self) -> &crate::labels::Labels {
        &self.call.opts.labels
    }

    /// The render profile (C2-H-140).
    #[must_use]
    pub fn profile(&self) -> Profile {
        self.call.opts.profile
    }

    /// The URL policy of the render (C2-H-160).
    #[must_use]
    pub fn url_policy(&self) -> &UrlPolicy {
        &self.call.opts.url_policy
    }

    /// The render mode (C2-H-122).
    #[must_use]
    pub fn mode(&self) -> Mode {
        self.call.opts.mode
    }

    /// Whether blocks carry their source line (C2-H-016).
    #[must_use]
    pub fn source_lines(&self) -> bool {
        self.call.opts.source_lines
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
        self.call.opts
    }

    pub(crate) fn label(&self, key: &str) -> Option<&str> {
        self.call.opts.labels.get(key)
    }
}

/// The authored id, classes and keys of an element as core writer pairs.
fn authored_pairs(
    attrs: Option<&crate::ast::owned::Attrs>,
    (lang, dir): (Option<&str>, Option<&str>),
    source_line: bool,
    pairs: &mut Vec<Attribute>,
) {
    use crate::html::url;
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
            || reserved(key)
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
