//! The extension host of `extensions.md` (C2-X), frozen as of 0.2.1. A host
//! registers an [`Extension`]: its declaration, a renderer per render channel
//! (C2-X-052) and an optional document transform (C2-X-053).

use super::deep_view::{is_away, on_caller};
use super::{Entry, Error, RenderOptions, Tree};
use crate::ast::preorder::{self, View};
use crate::html::Hooked;
use crate::options::Mode;
use crate::resolve::view::Reading;
use crate::snippet::expand::Kept;
use serde_json::Value;
use std::cell::{Cell, RefCell};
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

mod deep_content;
mod harness;
mod hook;
mod open_calls;
mod output;
pub(crate) mod places;
mod render_context;
mod returned;
pub(crate) use harness::{InsertTransform, SetLevelTransform, SetValueTransform};
pub(crate) use open_calls::OpenCall;
use open_calls::OpenCalls;
pub(crate) use output::CoreReport;
pub(crate) use output::is_void as is_void_element;
pub use output::{Attribute, AttributeValue, Content, Element, MAX_OUTPUT_DEPTH, Output};
use places::{Place, Places};
use render_context::CallState;
pub use render_context::{RenderContext, RenderNodes};
pub(crate) use returned::Returned;

/// A host renderer of extension nodes (C2-X-033, C2-X-034). It runs on the thread that called the engine.
///
/// The nodes of [`Output::Content`] can call renderers again, at most 256 calls inside each other (C2-X-092). The node
/// of a deeper call is written as its fallback, with `extension-renderer-failed`. A clone of the node a renderer got
/// is the same node: once it reached the limit, no renderer is called for it inside its own call.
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

/// The renderer a registration holds: host code and renderers of leaf nodes
/// receive the owned node, the others read the arena node in place.
pub(crate) trait ArenaRenderer: Send + Sync {
    fn render_arena<'n, 'a>(
        &self,
        node: &'n crate::ast::Node<'a>,
        origin: &crate::html::NodeOrigin<'_, '_>,
        _places: &Places<'n, 'a>,
        cx: &RenderContext<'_>,
    ) -> Result<Output, Error> {
        self.render_owned(&origin.node(node), cx)
    }

    fn render_owned(
        &self,
        node: &crate::ast::owned::Node,
        cx: &RenderContext<'_>,
    ) -> Result<Output, Error>;

    /// Whether the renderer hands its content lists back to the core. Host
    /// code may read a nested extension node itself.
    fn forwards(&self) -> bool {
        true
    }

    /// How the renderer uses the slots of its node.
    fn reading(&self) -> Reading {
        Reading::Node
    }
}

struct HostRenderer(Arc<dyn Renderer>);

impl HostRenderer {
    fn render_on_caller(
        &self,
        node: crate::ast::owned::Node,
        cx: &RenderContext<'_>,
    ) -> Result<Output, Error> {
        let renderer = Arc::clone(&self.0);
        let sent = cx.send();
        // Kept here, as it can be too deep to drop there.
        let node = Arc::new(node);
        let lent = Arc::clone(&node);
        let (output, ids) = on_caller(move || sent.with(|cx| renderer.render(&lent, cx)));
        cx.call.ids.replace(ids);
        output
    }
}

impl ArenaRenderer for HostRenderer {
    fn render_arena<'n, 'a>(
        &self,
        node: &'n crate::ast::Node<'a>,
        origin: &crate::html::NodeOrigin<'_, '_>,
        _places: &Places<'n, 'a>,
        cx: &RenderContext<'_>,
    ) -> Result<Output, Error> {
        if is_away() {
            return self.render_on_caller(origin.node(node), cx);
        }
        self.0.render(&origin.node(node), cx)
    }

    fn render_owned(
        &self,
        node: &crate::ast::owned::Node,
        cx: &RenderContext<'_>,
    ) -> Result<Output, Error> {
        if is_away() {
            return self.render_on_caller(node.clone(), cx);
        }
        self.0.render(node, cx)
    }

    fn forwards(&self) -> bool {
        false
    }
}

/// A document transform (C2-X-053): takes a copy of the resolved render view
/// and returns a view. It runs on the thread that called the engine.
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
    /// The transform for a render under `opts`.
    fn transform_for(&self, view: Tree, _opts: &RenderOptions) -> Result<Tree, Error> {
        self.transform(view)
    }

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
    Host(Arc<dyn DocumentTransform>),
    Engine(Box<dyn EngineTransform>),
}

impl TransformSlot {
    fn transform(&self, mut view: Tree, opts: &RenderOptions) -> Result<Tree, Error> {
        match self {
            Self::Host(t) if is_away() => {
                let transform = Arc::clone(t);
                view.document.mark_deep();
                on_caller(move || transform.transform(view))
            }
            Self::Host(t) => crate::resolve::fragment::suspended(|| t.transform(view)),
            Self::Engine(t) => t.transform_for(view, opts),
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
            .push((channel, Box::new(HostRenderer(Arc::new(renderer)))));
        self
    }

    /// Sets the document transform.
    #[must_use]
    pub fn with_transform(mut self, transform: impl DocumentTransform + 'static) -> Self {
        self.transform = Some(TransformSlot::Host(Arc::new(transform)));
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
        let mut names = Vec::new();
        let mut forwarding = Vec::new();
        let mut readings = Vec::new();
        for e in &self.list {
            let Some((_, renderer)) = e.renderers.iter().find(|(c, _)| *c == channel) else {
                continue;
            };
            let name = (e.declaration.name.clone(), e.declaration.version.clone());
            readings.push((name.0.clone(), name.1.clone(), renderer.reading()));
            if renderer.forwards() {
                forwarding.push(name.clone());
            }
            names.push(name);
        }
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
                let name = (name.to_string(), "1".to_string());
                let reading = if name.0 == "carve.tabs" {
                    Reading::Tabs
                } else {
                    Reading::Node
                };
                // A standard renderer goes before one that a host registers for its name.
                readings.insert(0, (name.0.clone(), name.1.clone(), reading));
                // The tabs renderer reads its tab nodes itself and forwards
                // the lists in them.
                forwarding.push(if name.0 == "carve.tabs" {
                    ("carve.tab".to_string(), "1".to_string())
                } else {
                    name.clone()
                });
                names.push(name);
            }
        }
        crate::resolve::view::Renderers {
            names,
            forwarding,
            readings,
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

    /// Puts `extension` in the place of any registered one of its name.
    pub(crate) fn put(&mut self, extension: Extension) {
        let name = &extension.declaration.name;
        self.list.retain(|e| e.declaration.name != *name);
        self.list.push(Arc::new(extension));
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

    pub(crate) fn transform(&self, mut view: Tree, opts: &RenderOptions) -> (Tree, Vec<Entry>) {
        let mut entries = Vec::new();
        let mut held: Option<usize> = None;
        for ext in &self.list {
            let Some(transform) = &ext.transform else {
                continue;
            };
            // C2-N-092: host code can take the files from the nodes; engine transforms keep them.
            let named = match transform {
                TransformSlot::Host(_) => crate::snippet::expand::Named::of(view.document()),
                TransformSlot::Engine(_) => None,
            };
            // An unchanged view has the same duplicate count, so counting
            // every result keeps the outcome without comparing wire forms.
            let failure = match transform.transform(view.clone(), opts) {
                Ok(next) => {
                    let before = *held.get_or_insert_with(|| duplicate_ids(&view));
                    let after = duplicate_ids(&next);
                    if after > before {
                        Some("an inserted node takes an id a preceding node holds".to_string())
                    } else {
                        held = Some(after);
                        view = next;
                        if let Some(named) = named
                            && view.document.with_mut(|doc| named.mend(doc))
                        {
                            view.json = std::sync::OnceLock::new();
                            held = None;
                        }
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
        mark: crate::api::WriterMark::None,
    }
}

/// The authored ids of a view that a preceding node already holds.
fn duplicate_ids(tree: &Tree) -> usize {
    let mut seen: HashSet<String> = HashSet::new();
    let mut duplicates = 0;
    if let Some(id) = tree.document().attrs.as_ref().and_then(|a| a.id.as_ref()) {
        seen.insert(id.clone());
    }
    // A claimed node's fallback is an inert record of the authored source.
    // Its ids coexist with those in the rendered slot, by design.
    preorder::visit(&tree.document().children, View::Shown, |node| {
        if let Some(id) = node.attrs().and_then(|a| a.id.as_ref())
            && !seen.insert(id.clone())
        {
            duplicates += 1;
        }
        true
    });
    duplicates
}

/// The renderers of one render call.
pub(crate) struct Host<'a> {
    registry: &'a Registry,
    standard: super::standard::Standard,
    fields: &'a super::extensions::HostFields,
    quotes: Option<crate::resolve::plain::QuoteGlyphs>,
    opts: &'a RenderOptions,
    call: CallState<'a>,
    open: OpenCalls,
    /// The content nodes that are written inside each other now.
    nested: Cell<usize>,
    /// What a fragment rendered inside a callback stands in.
    enclosing: RefCell<crate::html::ext_output::Enclosing>,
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
            call: CallState::new(opts, None, used_ids),
            open: OpenCalls::default(),
            nested: Cell::new(0),
            enclosing: RefCell::default(),
            declared: declared.filter(|d| d.is_array()),
            escape_opaque,
        }
    }

    fn render_parts(
        &self,
        children: &[crate::ast::owned::Node],
        depth: Option<usize>,
        kept: Option<&mut Kept>,
    ) -> crate::html::TreeParts {
        let arena = crate::Arena::new();
        let mut doc = crate::ast::Document {
            ast_version: "3.0",
            children: crate::ast::deep::nodes_in_arena(children, &arena),
            extensions: self.declared,
            ..Default::default()
        };
        let _side = kept.and_then(|kept| crate::snippet::expand::restore_some(doc.children, kept));
        // C2-X-034: a renderer is trusted host code, and its HTML is written
        // unchanged, so the nodes it renders need no reader checks either.
        // Only the HTML is kept, so the loss record is not built.
        // C2-X-033: the callback received a resolved child list. Resolving
        // that list as a document changes file visibility and note numbers.
        let files = crate::include::content_files(&mut doc, self.opts, &arena);
        let mut parts = crate::html::render_body_parts(
            &doc,
            &arena,
            self.opts,
            files.as_ref(),
            Some(self),
            // C2-H-208: the render of the document reports the shift, once.
            Some(None),
            depth,
            None,
        );
        if !parts.losses.is_empty() {
            parts.paths = crate::tree_paths::render_paths(doc.children, &parts, files.as_ref());
        }
        parts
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
            call: &self.call,
            block,
            depth,
            captioned,
        }
    }

    /// C2-X-050, C2-X-084: a renderer's output that passes the check; a
    /// failed renderer or check is reported by the core, which writes the fallback.
    fn checked(
        rendered: Result<Output, Error>,
        places: &[Place<'_, '_>],
        trusted_raw: bool,
    ) -> Result<Output, ()> {
        match rendered {
            Ok(output)
                if output::check(&output, trusted_raw).is_ok() && places::roles_hold(places) =>
            {
                Ok(output)
            }
            _ => Err(()),
        }
    }

    /// C2-H-222: in an old-only diff region a raw node is written as text.
    const fn hooked<'n, 'a>(
        &self,
        output: Output,
        places: Vec<Place<'n, 'a>>,
        call: OpenCall,
    ) -> Hooked<'n, 'a> {
        Hooked {
            call,
            output,
            places,
            raw_as_text: self.escape_opaque,
        }
    }

    /// The core render of the nodes of a content output node (C2-X-083).
    fn content(&self, content: &Content, kept: Option<&mut Kept>) -> crate::html::TreeParts {
        if content.block {
            // No heading of a slot opens a section (C2-H-026).
            return self.render_parts(&content.nodes, Some(content.depth.unwrap_or(0)), kept);
        }
        let paragraph =
            crate::ast::owned::Node::Paragraph(Box::new(crate::ast::owned::Paragraph {
                children: content.nodes.iter().cloned().collect(),
                ..Default::default()
            }));
        let mut parts = self.render_parts(&[paragraph], None, kept);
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
