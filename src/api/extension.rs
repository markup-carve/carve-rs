//! The extension host of `extensions.md` (C2-X), frozen as of 0.2.1. A host
//! registers an [`Extension`]: its declaration, a renderer per render channel
//! (C2-X-052) and an optional document transform (C2-X-053).

use super::{Entry, Error, RenderOptions, Tree};
use crate::html::Hooked;
use crate::options::Mode;
use serde_json::Value;
use std::cell::RefCell;
use std::collections::HashSet;
use std::sync::Arc;

/// An extension declaration (C2-A-017).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
#[non_exhaustive]
pub struct ExtensionDeclaration {
    /// The qualified name (C2-A-123).
    pub name: String,
    /// The version required by this extension.
    pub version: String,
    /// Whether this extension must be recognized to read the tree.
    pub required: bool,
    /// The tree slots this extension declares.
    pub slots: Vec<String>,
}

impl ExtensionDeclaration {
    /// A declaration with no slots and no required fallback.
    #[must_use]
    pub fn new(name: impl Into<String>, version: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            version: version.into(),
            required: false,
            slots: Vec::new(),
        }
    }
}

/// The render channel a renderer registers for (C2-X-052).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Channel {
    /// Selected under `mode: interactive`.
    Interactive,
    /// The build-time channel, selected under `mode: static`.
    BuildTime,
}

impl Channel {
    const fn of(mode: Mode) -> Self {
        match mode {
            Mode::Interactive => Self::Interactive,
            Mode::Static => Self::BuildTime,
        }
    }
}

mod harness;
mod hook;
mod output;
mod render_context;
pub(crate) use harness::{InsertTransform, SetLevelTransform, SetValueTransform};
pub(crate) use output::is_void as is_void_element;
pub use output::{Attribute, AttributeValue, Content, Element, MAX_OUTPUT_DEPTH, Output};
pub(crate) use render_context::escape_attribute;
pub use render_context::{RenderContext, RenderNodes};

/// A host renderer of extension nodes (C2-X-033, C2-X-034).
pub trait Renderer: Send + Sync {
    /// The output of one typed extension node (C2-X-083), which the host
    /// checks (C2-X-084) and writes (C2-X-085).
    ///
    /// # Errors
    ///
    /// Any error; the engine writes the fallback and reports
    /// `extension-renderer-failed` (C2-X-050), as it does for output that
    /// fails the check.
    fn render(&self, node: &super::ast::Node, cx: &RenderContext<'_>) -> Result<Output, Error>;
}

/// The renderer a registration holds: host code, which receives the owned
/// node, or a standard renderer, which reads the arena node in place.
pub(crate) trait ArenaRenderer: Send + Sync {
    fn render_arena(
        &self,
        node: &crate::ast::Node<'_>,
        origin: &crate::html::NodeOrigin<'_, '_>,
        cx: &RenderContext<'_>,
    ) -> Result<Output, Error>;

    fn render_owned(
        &self,
        node: &crate::ast::owned::Node,
        cx: &RenderContext<'_>,
    ) -> Result<Output, Error> {
        let arena = crate::Arena::new();
        let origin = crate::html::NodeOrigin {
            arena: Some(&arena),
            ..Default::default()
        };
        self.render_arena(&node.in_arena(&arena), &origin, cx)
    }
}

struct HostRenderer(Box<dyn Renderer>);

impl ArenaRenderer for HostRenderer {
    fn render_arena(
        &self,
        node: &crate::ast::Node<'_>,
        origin: &crate::html::NodeOrigin<'_, '_>,
        cx: &RenderContext<'_>,
    ) -> Result<Output, Error> {
        self.0.render(&origin.node(node), cx)
    }

    fn render_owned(
        &self,
        node: &crate::ast::owned::Node,
        cx: &RenderContext<'_>,
    ) -> Result<Output, Error> {
        self.0.render(node, cx)
    }
}

/// The standard renderers, engine code that writes its HTML through the
/// interchange representation; registered with `trusted_raw`.
pub(crate) trait JsonRenderer: Send + Sync {
    fn render_json(&self, node: &Value, cx: &RenderContext<'_>) -> Result<String, Error>;

    fn render_typed(
        &self,
        _node: &crate::ast::Node<'_>,
        _cx: &RenderContext<'_>,
    ) -> Option<Result<String, Error>> {
        None
    }
}

impl<T: JsonRenderer> ArenaRenderer for T {
    fn render_arena(
        &self,
        node: &crate::ast::Node<'_>,
        _origin: &crate::html::NodeOrigin<'_, '_>,
        cx: &RenderContext<'_>,
    ) -> Result<Output, Error> {
        if let Some(result) = JsonRenderer::render_typed(self, node, cx) {
            return result.map(Output::Raw);
        }
        let value = serde_json::to_value(node)
            .map_err(|error| Error::option("renderer", error.to_string()))?;
        self.render_json(&value, cx).map(Output::Raw)
    }
}

/// A document transform (C2-X-053): takes a copy of the resolved render view
/// and returns a view.
pub trait DocumentTransform: Send + Sync {
    /// # Errors
    ///
    /// Any error; the engine keeps the input view and reports
    /// `extension-transform-failed` (C2-X-055).
    fn transform(&self, view: Tree) -> Result<Tree, Error>;
}

/// The engine's own transforms, which may also edit an owned or arena view
/// in place.
pub(crate) trait EngineTransform: DocumentTransform {
    /// Whether this transform can edit a resolved, owned render view without
    /// a fallible callback or an observable intermediate tree.
    fn supports_owned(&self) -> bool {
        false
    }

    /// The in-place form; infallible, and it leaves the tree valid.
    fn transform_owned(&self, _view: &mut crate::ast::owned::Document) {}

    /// Whether this owned transform reads no resolution result (C2-A-135),
    /// so it may run with the claims on the parsed tree in an arena
    /// (carve-rs#4366).
    fn supports_parsed_arena(&self) -> bool {
        false
    }

    /// The arena form, with the result of [`EngineTransform::transform_owned`].
    fn transform_parsed_arena<'a>(
        &self,
        _doc: &mut crate::ast::Document<'a>,
        _arena: &'a crate::Arena,
    ) {
    }
}

/// The transform slot of an engine registration.
pub(crate) fn engine_transform(transform: Box<dyn EngineTransform>) -> TransformSlot {
    TransformSlot::Engine(transform)
}

/// The transform of a registration: host code, or an engine transform.
pub(crate) enum TransformSlot {
    Host(Box<dyn DocumentTransform>),
    Engine(Box<dyn EngineTransform>),
}

impl TransformSlot {
    fn transform(&self, view: Tree) -> Result<Tree, Error> {
        match self {
            Self::Host(t) => crate::resolve::fragment::suspended(|| t.transform(view)),
            Self::Engine(t) => t.transform(view),
        }
    }

    fn engine(&self) -> Option<&dyn EngineTransform> {
        match self {
            Self::Host(_) => None,
            Self::Engine(t) => Some(&**t),
        }
    }
}

/// One registration: a declaration with its renderers and an optional
/// transform.
#[non_exhaustive]
pub struct Extension {
    pub(crate) declaration: ExtensionDeclaration,
    pub(crate) renderers: Vec<(Channel, Box<dyn ArenaRenderer>)>,
    pub(crate) transform: Option<TransformSlot>,
    pub(crate) trusted_raw: bool,
}

impl Extension {
    /// An extension with no renderers or document transform yet.
    #[must_use]
    pub fn new(declaration: ExtensionDeclaration) -> Self {
        Self {
            declaration,
            renderers: Vec::new(),
            transform: None,
            trusted_raw: false,
        }
    }

    /// Adds the renderer of a channel; a second one for the same channel
    /// fails at registration.
    #[must_use]
    pub fn with_renderer(mut self, channel: Channel, renderer: impl Renderer + 'static) -> Self {
        self.renderers
            .push((channel, Box::new(HostRenderer(Box::new(renderer)))));
        self
    }

    /// Sets the document transform.
    #[must_use]
    pub fn with_transform(mut self, transform: impl DocumentTransform + 'static) -> Self {
        self.transform = Some(TransformSlot::Host(Box::new(transform)));
        self
    }

    /// C2-X-086: whether the host writes the [`Output::Raw`] nodes of this
    /// extension's renderers unchanged. False by default, and raw output
    /// then fails the check.
    #[must_use]
    pub const fn with_trusted_raw(mut self, trusted: bool) -> Self {
        self.trusted_raw = trusted;
        self
    }

    /// The declaration.
    #[must_use]
    pub const fn declaration(&self) -> &ExtensionDeclaration {
        &self.declaration
    }

    /// Whether a renderer is registered for `channel`.
    #[must_use]
    pub fn renders(&self, channel: Channel) -> bool {
        self.renderers.iter().any(|(c, _)| *c == channel)
    }

    /// Whether the extension has a document transform.
    #[must_use]
    pub const fn has_transform(&self) -> bool {
        self.transform.is_some()
    }

    /// Whether raw output of its renderers is written (C2-X-086).
    #[must_use]
    pub const fn trusted_raw(&self) -> bool {
        self.trusted_raw
    }
}

impl std::fmt::Debug for Extension {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Extension")
            .field("declaration", &self.declaration)
            .field("renderers", &self.renderers.len())
            .field("transform", &self.transform.is_some())
            .field("trusted_raw", &self.trusted_raw)
            .finish()
    }
}

/// The registered extensions of a host, in registration order.
#[derive(Debug, Clone, Default)]
pub(crate) struct Registry {
    list: Vec<Arc<Extension>>,
}

impl Registry {
    pub(crate) fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    pub(crate) fn declarations(&self) -> Vec<ExtensionDeclaration> {
        self.list.iter().map(|e| e.declaration.clone()).collect()
    }

    pub(crate) fn declaration(&self, name: &str) -> Option<ExtensionDeclaration> {
        self.list
            .iter()
            .find(|e| e.declaration.name == name)
            .map(|e| e.declaration.clone())
    }

    /// The extensions with a renderer in the channel of `opts.mode`, the
    /// standard renderers of `standard` among them, and the extension axes
    /// the profile admits (C2-X-032, C2-H-163).
    pub(crate) fn rendered_in(
        &self,
        opts: &RenderOptions,
        standard: super::standard::Standard,
    ) -> crate::resolve::view::Renderers {
        let channel = Channel::of(opts.mode);
        let mut names: Vec<(String, String)> = self
            .list
            .iter()
            .filter(|e| e.renderers.iter().any(|(c, _)| *c == channel))
            .map(|e| (e.declaration.name.clone(), e.declaration.version.clone()))
            .collect();
        let standard_names = [
            ("carve.tabs", standard.tabs_renderer),
            ("carve.imgFence.img", standard.renders("carve.imgFence.img")),
            (
                "carve.imgFence.image",
                standard.renders("carve.imgFence.image"),
            ),
        ];
        for (name, on) in standard_names {
            if on {
                names.push((name.to_string(), "1".to_string()));
            }
        }
        crate::resolve::view::Renderers {
            names,
            block: crate::html::profile::admits(opts.profile, "block_extension", true),
            inline: crate::html::profile::admits(opts.profile, "inline_extension", false),
        }
    }

    /// Whether the extension of this name and version has a renderer.
    pub(crate) fn renders(&self, d: &ExtensionDeclaration) -> bool {
        self.list.iter().any(|e| {
            e.declaration.name == d.name
                && e.declaration.version == d.version
                && !e.renderers.is_empty()
        })
    }

    /// Puts `extension` in the place of the registered one of its name and version.
    pub(crate) fn replace(&mut self, extension: Extension) {
        let d = &extension.declaration;
        if let Some(slot) = self
            .list
            .iter_mut()
            .find(|e| e.declaration.name == d.name && e.declaration.version == d.version)
        {
            *slot = Arc::new(extension);
        }
    }

    pub(crate) fn register(&mut self, extension: Extension) -> Result<(), Error> {
        let d = &extension.declaration;
        if !d.name.contains('.') || d.name.starts_with('.') || d.name.ends_with('.') {
            return Err(Error::option(
                "extensions",
                format!("{} is not a qualified extension name", d.name),
            ));
        }
        if d.version.is_empty() {
            return Err(Error::option(
                "extensions",
                format!("{} has no version", d.name),
            ));
        }
        if self
            .list
            .iter()
            .any(|e| e.declaration.name == d.name && e.declaration.version == d.version)
        {
            return Err(Error::option(
                "extensions",
                format!("{} {} is already registered", d.name, d.version),
            ));
        }
        for channel in [Channel::Interactive, Channel::BuildTime] {
            if extension
                .renderers
                .iter()
                .filter(|(c, _)| *c == channel)
                .count()
                > 1
            {
                return Err(Error::option(
                    "extensions",
                    format!("{} registers two renderers for one channel", d.name),
                ));
            }
        }
        self.list.push(Arc::new(extension));
        Ok(())
    }

    /// C2-X-053 to C2-X-055: runs the transforms in registration order, each
    /// on a copy of the previous view; a failed transform leaves its input.
    pub(crate) fn has_transforms(&self) -> bool {
        self.list.iter().any(|e| e.transform.is_some())
    }

    pub(crate) fn owned_transforms_only(&self) -> bool {
        self.has_transforms()
            && self
                .list
                .iter()
                .filter_map(|e| e.transform.as_ref())
                .all(|transform| {
                    transform
                        .engine()
                        .is_some_and(EngineTransform::supports_owned)
                })
    }

    pub(crate) fn parsed_arena_transforms_only(&self) -> bool {
        self.list
            .iter()
            .filter_map(|e| e.transform.as_ref())
            .all(|transform| {
                transform
                    .engine()
                    .is_some_and(EngineTransform::supports_parsed_arena)
            })
    }

    pub(crate) fn transform_parsed_arena<'a>(
        &self,
        doc: &mut crate::ast::Document<'a>,
        arena: &'a crate::Arena,
    ) {
        for transform in self
            .list
            .iter()
            .filter_map(|e| e.transform.as_ref()?.engine())
        {
            transform.transform_parsed_arena(doc, arena);
        }
    }

    pub(crate) fn transform_owned(&self, view: &mut crate::ast::owned::Document) {
        for transform in self
            .list
            .iter()
            .filter_map(|e| e.transform.as_ref()?.engine())
        {
            transform.transform_owned(view);
        }
    }

    pub(crate) fn transform(&self, mut view: Tree) -> (Tree, Vec<Entry>) {
        let mut entries = Vec::new();
        let mut held: Option<usize> = None;
        for ext in &self.list {
            let Some(transform) = &ext.transform else {
                continue;
            };
            // An unchanged view has the same duplicate count, so counting
            // every result keeps the outcome without comparing wire forms.
            let failure = match transform.transform(view.clone()) {
                Ok(next) => {
                    let before = *held.get_or_insert_with(|| duplicate_ids(&view));
                    let after = duplicate_ids(&next);
                    if after > before {
                        Some("an inserted node takes an id a preceding node holds".to_string())
                    } else {
                        held = Some(after);
                        view = next;
                        None
                    }
                }
                Err(e) => Some(e.to_string()),
            };
            if let Some(why) = failure {
                entries.push(failure_entry(
                    "extension-transform-failed",
                    &format!(
                        "The document transform of the extension \"{}\" failed: {why}",
                        ext.declaration.name
                    ),
                ));
            }
        }
        (view, entries)
    }
}

fn failure_entry(code: &str, message: &str) -> Entry {
    Entry {
        code: code.into(),
        severity: "warning".into(),
        channel: "render-loss".into(),
        message: message.to_string(),
        path: None,
        range: None,
        file: None,
        foreign_type: None,
        assessment: None,
        included_by: Vec::new(),
    }
}

/// The authored ids of a view that a preceding node already holds.
fn duplicate_ids(tree: &Tree) -> usize {
    fn visit(
        node: &crate::ast::owned::Node,
        seen: &mut HashSet<String>,
        duplicates: &mut usize,
        depth: usize,
    ) {
        if depth > crate::resolve::WALK_CAP {
            return;
        }
        if let Some(id) = node.attrs().and_then(|a| a.id.as_ref())
            && !seen.insert(id.clone())
        {
            *duplicates += 1;
        }
        // A claimed node's fallback is an inert record of the authored source.
        // Its ids coexist with those in the rendered slot, by design.
        match node {
            crate::ast::owned::Node::BlockExtension(ext) => {
                for child in &ext.children {
                    visit(child, seen, duplicates, depth + 1);
                }
            }
            crate::ast::owned::Node::InlineExtension(ext) => {
                for child in &ext.children {
                    visit(child, seen, duplicates, depth + 1);
                }
            }
            _ => node.for_each_child(&mut |child| visit(child, seen, duplicates, depth + 1)),
        }
        let slots = match node {
            crate::ast::owned::Node::BlockExtension(ext) => ext.slots.as_ref(),
            crate::ast::owned::Node::InlineExtension(ext) => ext.slots.as_ref(),
            _ => None,
        };
        for slot in slots.into_iter().flatten() {
            for child in &slot.nodes {
                visit(child, seen, duplicates, depth + 1);
            }
        }
    }
    let mut seen: HashSet<String> = HashSet::new();
    let mut duplicates = 0;
    if let Some(id) = tree.document().attrs.as_ref().and_then(|a| a.id.as_ref()) {
        seen.insert(id.clone());
    }
    for node in &tree.document().children {
        visit(node, &mut seen, &mut duplicates, 0);
    }
    duplicates
}

/// The renderers of one render call.
pub(crate) struct Host<'a> {
    registry: &'a Registry,
    standard: super::standard::Standard,
    fields: &'a super::extensions::HostFields,
    quotes: Option<crate::resolve::plain::QuoteGlyphs>,
    opts: &'a RenderOptions,
    failed: RefCell<Vec<String>>,
    /// Note targets inherited by a fragment rendered inside a callback.
    note_ids: RefCell<Vec<String>>,
    /// Read from the resolved view on the first control id the render takes.
    ids: RefCell<Option<super::standard::UsedIds>>,
    used_ids: &'a dyn Fn() -> super::standard::UsedIds,
    /// The declarations of the view, so a slot's extension nodes read back.
    declared: Option<&'a Value>,
    escape_opaque: bool,
}

impl<'a> Host<'a> {
    pub(crate) fn new(
        registry: &'a Registry,
        standard: super::standard::Standard,
        fields: &'a super::extensions::HostFields,
        opts: &'a RenderOptions,
        used_ids: &'a dyn Fn() -> super::standard::UsedIds,
        declared: Option<&'a Value>,
        escape_opaque: bool,
    ) -> Self {
        Self {
            registry,
            standard,
            fields,
            quotes: fields.quote_glyphs(),
            opts,
            failed: RefCell::new(Vec::new()),
            note_ids: RefCell::new(Vec::new()),
            ids: RefCell::new(None),
            used_ids,
            declared: declared.filter(|d| d.is_array()),
            escape_opaque,
        }
    }

    fn next_id(&self, prefix: &str) -> String {
        let mut ids = self.ids.borrow_mut();
        ids.get_or_insert_with(self.used_ids).next(prefix)
    }

    fn next_tabs_id(&self, count: usize, aria: bool) -> String {
        let mut ids = self.ids.borrow_mut();
        ids.get_or_insert_with(self.used_ids).next_tabs(count, aria)
    }

    /// The `extension-renderer-failed` entries of the call (C2-X-050).
    pub(crate) fn failures(&self) -> Vec<Entry> {
        self.failed
            .borrow()
            .iter()
            .map(|name| {
                failure_entry(
                    "extension-renderer-failed",
                    &format!(
                        "The renderer of the extension \"{name}\" failed; its fallback was written unresolved"
                    ),
                )
            })
            .collect()
    }

    fn render_list(&self, nodes: &Value) -> Result<String, Error> {
        let children: Vec<crate::ast::owned::Node> = crate::ast::owned::Wire::de(nodes)
            .map_err(|e: serde_json::Error| Error::option("nodes", e.to_string()))?;
        Ok(self.render_nodes(&children))
    }

    fn render_nodes(&self, children: &[crate::ast::owned::Node]) -> String {
        self.render_nodes_at(children, None)
    }

    fn render_nodes_at(
        &self,
        children: &[crate::ast::owned::Node],
        depth: Option<usize>,
    ) -> String {
        self.render_parts(children, depth).html
    }

    fn render_parts(
        &self,
        children: &[crate::ast::owned::Node],
        depth: Option<usize>,
    ) -> crate::html::TreeParts {
        let arena = crate::Arena::new();
        let mut doc = crate::ast::Document {
            ast_version: "3.0",
            children: arena.nodes_from(children),
            extensions: self.declared,
            ..Default::default()
        };
        // C2-X-034: a renderer is trusted host code, and its HTML is written
        // unchanged, so the nodes it renders need no reader checks either.
        // Only the HTML is kept, so the loss record is not built.
        let files = crate::resolve_kept(&mut doc, self.opts, &arena);
        crate::html::render_body_parts(
            &doc,
            &arena,
            self.opts,
            files.as_ref(),
            Some(self),
            None,
            depth,
            None,
        )
    }
}

impl Host<'_> {
    /// The renderer of the selected channel for an extension node, with its
    /// registration's `trusted_raw`.
    fn renderer(&self, name: &str, version: Option<&str>) -> Option<(&dyn ArenaRenderer, bool)> {
        let channel = Channel::of(self.opts.mode);
        self.registry
            .list
            .iter()
            .filter(|e| e.declaration.name == name)
            .filter(|e| version.is_none_or(|v| v == e.declaration.version))
            .find_map(|e| {
                e.renderers
                    .iter()
                    .find(|(c, _)| *c == channel)
                    .map(|(_, r)| (&**r, e.trusted_raw))
            })
    }

    const fn context(&self, block: bool, depth: usize, captioned: bool) -> RenderContext<'_> {
        RenderContext {
            host: self,
            block,
            depth,
            captioned,
        }
    }

    /// C2-X-050, C2-X-084: a renderer's output that passes the check; a
    /// failed renderer or check is recorded and the fallback follows.
    fn checked(
        &self,
        name: &str,
        rendered: Result<Output, Error>,
        trusted_raw: bool,
    ) -> Result<Output, ()> {
        match rendered {
            Ok(output) if output::check(&output, trusted_raw).is_ok() => Ok(output),
            _ => {
                self.failed.borrow_mut().push(name.to_string());
                Err(())
            }
        }
    }

    /// C2-H-222: in an old-only diff region a raw node is written as text.
    const fn hooked(&self, output: Output) -> Hooked {
        Hooked {
            output,
            raw_as_text: self.escape_opaque,
        }
    }

    /// The core render of the nodes of a content output node (C2-X-083).
    fn content(&self, content: &Content) -> crate::html::TreeParts {
        if content.block {
            return self.render_parts(&content.nodes, content.depth);
        }
        let paragraph =
            crate::ast::owned::Node::Paragraph(Box::new(crate::ast::owned::Paragraph {
                children: content.nodes.iter().cloned().collect(),
                ..Default::default()
            }));
        let mut parts = self.render_parts(&[paragraph], None);
        if let Some(inner) = parts
            .html
            .strip_prefix("<p>")
            .and_then(|h| h.strip_suffix("</p>"))
        {
            parts.html = inner.to_string();
        }
        parts
    }
}
