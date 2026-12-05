//! PROVISIONAL: the extension host of `extensions.md` (C2-X). A host registers
//! an [`Extension`]: its declaration, renderers per render channel (C2-X-052)
//! and an optional document transform (C2-X-053). The engine has no standard
//! extensions yet, so only host code registers. These types may change before
//! 0.2 is final.

use super::{Entry, Error, Options, Tree};
use crate::options::Mode;
use serde_json::Value;
use std::cell::RefCell;
use std::collections::HashSet;
use std::sync::Arc;

/// An extension declaration (C2-A-017).
#[derive(Debug, Clone, PartialEq, Eq)]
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

/// What a renderer receives beside the node (C2-X-033).
pub struct RenderContext<'a> {
    host: &'a Host<'a>,
    /// Whether the node is a block extension.
    pub block: bool,
    depth: usize,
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
    ///
    /// # Errors
    ///
    /// [`Error::Tree`] for nodes the reader refuses.
    pub fn render_blocks(&self, nodes: &Value) -> Result<String, Error> {
        self.host.render_list(nodes)
    }

    /// [`RenderContext::render_blocks`] as the body of a container at
    /// `depth`: every line indented by it, no top-level sections.
    pub(crate) fn render_blocks_at(&self, nodes: &Value, depth: usize) -> Result<String, Error> {
        let children: Vec<crate::ast::owned::Node> = serde::Deserialize::deserialize(nodes)
            .map_err(|e: serde_json::Error| Error::option("nodes", e.to_string()))?;
        Ok(self.host.render_nodes_at(&children, Some(depth)))
    }

    /// [`RenderContext::render_blocks`] of one block node.
    pub(crate) fn render_block(&self, node: &Value) -> Result<String, Error> {
        let node: crate::ast::owned::Node = serde::Deserialize::deserialize(node)
            .map_err(|e: serde_json::Error| Error::option("nodes", e.to_string()))?;
        Ok(self.host.render_nodes(&[node]))
    }

    /// The plain text of inline nodes, as an accessible name reads it.
    #[must_use]
    pub fn plain_text(&self, nodes: &[Value]) -> String {
        super::standard::plain_text(nodes)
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
    pub fn attributes(&self, node: &Value) -> String {
        self.attributes_styled_on(node, Vec::new(), None)
    }

    /// Writes the attributes of an arena node without a JSON conversion.
    #[must_use]
    pub fn attributes_node(&self, node: &crate::ast::Node<'_>) -> String {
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
        parts: &super::extensions::Parts<'_>,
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
    ///
    /// # Errors
    ///
    /// As [`RenderContext::render_blocks`].
    pub fn render_inlines(&self, nodes: &Value) -> Result<String, Error> {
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

/// A host renderer of extension nodes (C2-X-033, C2-X-034): trusted code
/// whose HTML is written unchanged.
pub trait Renderer: Send + Sync {
    /// Writes the HTML of one typed extension node.
    ///
    /// # Errors
    ///
    /// Any error; the engine writes the fallback and reports
    /// `extension-renderer-failed` (C2-X-050).
    fn render(
        &self,
        node: &super::ast::ArenaNode<'_>,
        cx: &RenderContext<'_>,
    ) -> Result<String, Error>;
}

/// Internal bridge for the standard renderers while their recipes use the
/// interchange representation. Hosts implement [`Renderer`] with typed nodes.
pub(crate) trait JsonRenderer: Send + Sync {
    fn render_json(&self, node: &Value, cx: &RenderContext<'_>) -> Result<String, Error>;

    fn render_typed(
        &self,
        _node: &super::ast::ArenaNode<'_>,
        _cx: &RenderContext<'_>,
    ) -> Option<Result<String, Error>> {
        None
    }
}

impl<T: JsonRenderer> Renderer for T {
    fn render(
        &self,
        node: &super::ast::ArenaNode<'_>,
        cx: &RenderContext<'_>,
    ) -> Result<String, Error> {
        if let Some(result) = JsonRenderer::render_typed(self, node, cx) {
            return result;
        }
        let value = serde_json::to_value(node)
            .map_err(|error| Error::option("renderer", error.to_string()))?;
        self.render_json(&value, cx)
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

    /// Whether this transform can edit a resolved, owned render view without
    /// a fallible host callback or an observable intermediate tree.
    #[doc(hidden)]
    fn supports_owned(&self) -> bool {
        false
    }

    /// The in-place form for engine transforms that opt in above. It must be
    /// infallible and leave the tree valid.
    #[doc(hidden)]
    fn transform_owned(&self, _view: &mut crate::ast::owned::Document) {}

    /// Whether this owned transform reads no resolution result (C2-A-135),
    /// so it may run with the claims on the parsed tree in an arena, before
    /// the one resolve of the render (carve-rs#4366).
    #[doc(hidden)]
    fn supports_parsed_arena(&self) -> bool {
        false
    }

    /// The arena form for transforms that opt in above, with the same
    /// result as [`DocumentTransform::transform_owned`].
    #[doc(hidden)]
    fn transform_parsed_arena<'a>(
        &self,
        _doc: &mut crate::ast::Document<'a>,
        _arena: &'a crate::Arena,
    ) {
    }
}

/// One registration: a declaration with its renderers and an optional transform.
#[non_exhaustive]
pub struct Extension {
    /// The extension declaration.
    pub declaration: ExtensionDeclaration,
    /// Renderers registered for this extension.
    pub renderers: Vec<(Channel, Box<dyn Renderer>)>,
    /// An optional document transform.
    pub transform: Option<Box<dyn DocumentTransform>>,
}

impl Extension {
    /// An extension with no renderers or document transform yet.
    #[must_use]
    pub fn new(declaration: ExtensionDeclaration) -> Self {
        Self {
            declaration,
            renderers: Vec::new(),
            transform: None,
        }
    }
}

impl std::fmt::Debug for Extension {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Extension")
            .field("declaration", &self.declaration)
            .field("renderers", &self.renderers.len())
            .field("transform", &self.transform.is_some())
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

    pub(crate) fn declaration(&self, name: &str) -> Option<ExtensionDeclaration> {
        self.list
            .iter()
            .find(|e| e.declaration.name == name)
            .map(|e| e.declaration.clone())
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
                .all(|transform| transform.supports_owned())
    }

    pub(crate) fn parsed_arena_transforms_only(&self) -> bool {
        self.list
            .iter()
            .filter_map(|e| e.transform.as_ref())
            .all(|transform| transform.supports_parsed_arena())
    }

    pub(crate) fn transform_parsed_arena<'a>(
        &self,
        doc: &mut crate::ast::Document<'a>,
        arena: &'a crate::Arena,
    ) {
        for transform in self.list.iter().filter_map(|e| e.transform.as_ref()) {
            transform.transform_parsed_arena(doc, arena);
        }
    }

    pub(crate) fn transform_owned(&self, view: &mut crate::ast::owned::Document) {
        for transform in self.list.iter().filter_map(|e| e.transform.as_ref()) {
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
        // Extension slots carry nodes as JSON until the host renderer reads them.
        match node {
            crate::ast::owned::Node::BlockExtension(ext) => {
                if let Some(slots) = &ext.slots {
                    visit_json(slots, seen, duplicates);
                }
            }
            crate::ast::owned::Node::InlineExtension(ext) => {
                if let Some(slots) = &ext.slots {
                    visit_json(slots, seen, duplicates);
                }
            }
            _ => {}
        }
    }
    fn visit_json(root: &Value, seen: &mut HashSet<String>, duplicates: &mut usize) {
        let mut pending = vec![root];
        while let Some(value) = pending.pop() {
            match value {
                Value::Object(map) => {
                    if let Some(id) = map
                        .get("attrs")
                        .and_then(|a| a.get("id"))
                        .and_then(Value::as_str)
                        && !seen.insert(id.to_string())
                    {
                        *duplicates += 1;
                    }
                    pending.extend(map.iter().filter_map(|(key, value)| {
                        (!matches!(
                            key.as_str(),
                            "fallback" | "source" | "payload" | "props" | "metadata" | "data"
                        ))
                        .then_some(value)
                    }));
                }
                Value::Array(items) => pending.extend(items),
                _ => {}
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
    opts: &'a Options,
    failed: RefCell<Vec<String>>,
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
        opts: &'a Options,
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
        let children: Vec<crate::ast::owned::Node> = serde::Deserialize::deserialize(nodes)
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
        let arena = crate::Arena::new();
        let mut doc = crate::ast::Document {
            ast_version: "2.0",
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
            self.opts,
            files.as_ref(),
            Some(self),
            None,
            depth,
            None,
        )
        .0
    }
}

impl Host<'_> {
    /// The renderer of the selected channel for an extension node.
    fn renderer(&self, name: &str, version: Option<&str>) -> Option<&dyn Renderer> {
        let channel = Channel::of(self.opts.mode);
        self.registry
            .list
            .iter()
            .filter(|e| e.declaration.name == name)
            .filter(|e| version.is_none_or(|v| v == e.declaration.version))
            .find_map(|e| e.renderers.iter().find(|(c, _)| *c == channel))
            .map(|(_, r)| &**r)
    }
}

impl crate::html::ExtensionHook for Host<'_> {
    fn semantic_keys(&self) -> Option<super::extensions::SemanticKeys> {
        self.fields.semantic_keys
    }

    fn quotes(&self) -> Option<&crate::resolve::plain::QuoteGlyphs> {
        self.quotes.as_ref()
    }

    fn render(
        &self,
        node: &Value,
        block: bool,
        depth: usize,
        captioned: bool,
    ) -> Option<Result<String, ()>> {
        let name = node.get("name").and_then(Value::as_str)?;
        let version = node.get("version").and_then(Value::as_str);
        if name == "carve.tabs" && self.standard.tabs_renderer && version == Some("1") {
            let cx = RenderContext {
                host: self,
                block,
                depth,
                captioned,
            };
            let group = || {
                let count = node
                    .pointer("/slots/tabs")
                    .and_then(Value::as_array)
                    .map_or(0, Vec::len);
                self.next_tabs_id(count, self.standard.tabs_aria)
            };
            return Some(
                super::standard::render_tabs(node, &cx, &group, self.standard.tabs_aria).map_err(
                    |_| {
                        self.failed.borrow_mut().push(name.to_string());
                    },
                ),
            );
        }
        if self.standard.renders(name) && version == Some("1") {
            let cx = RenderContext {
                host: self,
                block,
                depth,
                captioned,
            };
            return Some(
                super::img_fence::render(node, &|n| cx.attributes_on(n, "img")).ok_or_else(|| {
                    self.failed.borrow_mut().push(name.to_string());
                }),
            );
        }
        None
    }

    fn render_node(
        &self,
        node: &crate::ast::Node<'_>,
        block: bool,
        depth: usize,
        captioned: bool,
    ) -> Option<Option<Result<String, ()>>> {
        let (name, version) = match node {
            crate::ast::Node::BlockExtension(e) => (e.name, Some(e.version)),
            crate::ast::Node::InlineExtension(e) => (e.name, e.version),
            _ => return None,
        };
        let standard =
            (name == "carve.tabs" && self.standard.tabs_renderer) || self.standard.renders(name);
        if standard && version == Some("1") {
            return None;
        }
        let Some(renderer) = self.renderer(name, version) else {
            return Some(None);
        };
        let cx = RenderContext {
            host: self,
            block,
            depth,
            captioned,
        };
        let rendered = renderer.render(node, &cx);
        Some(Some(
            rendered
                .map(|html| {
                    if self.escape_opaque {
                        crate::html::esc::text_str(&html)
                    } else {
                        html
                    }
                })
                .map_err(|_| {
                    self.failed.borrow_mut().push(name.to_string());
                }),
        ))
    }
}

/// A transform with no host code: inserts `node` after the node at the JSON
/// pointer `after` (the `documentTransforms` form of the conformance host).
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct InsertTransform {
    /// The source position after which the value is inserted.
    pub after: String,
    /// The tree node inserted by this edit.
    pub node: Value,
}

impl InsertTransform {
    /// Insert a tree node after the node at `after`.
    #[must_use]
    pub fn new(after: impl Into<String>, node: Value) -> Self {
        Self {
            after: after.into(),
            node,
        }
    }
}

impl DocumentTransform for InsertTransform {
    fn transform(&self, view: Tree) -> Result<Tree, Error> {
        let mut value: Value = crate::api::deep_json(&super::encode_tree(&view))
            .map_err(|e| Error::option("documentTransforms", e.to_string()))?;
        let missing = || Error::option("documentTransforms", format!("no node at {}", self.after));
        let (parent, index) = self.after.rsplit_once('/').ok_or_else(missing)?;
        let index: usize = index.parse().map_err(|_| missing())?;
        let list = value
            .pointer_mut(parent)
            .and_then(Value::as_array_mut)
            .filter(|l| index < l.len())
            .ok_or_else(missing)?;
        list.insert(index + 1, self.node.clone());
        let mut next = Tree::from_value(&value)?;
        next.set_file(view.top.clone());
        Ok(next)
    }
}

/// A conformance host action that sets the `value` of the node at `after`.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct SetValueTransform {
    /// The source position after which the value is inserted.
    pub after: String,
    /// The value inserted by this edit.
    pub value: String,
}

impl SetValueTransform {
    /// Replace the value of the node at `after`.
    #[must_use]
    pub fn new(after: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            after: after.into(),
            value: value.into(),
        }
    }
}

impl DocumentTransform for SetValueTransform {
    fn transform(&self, view: Tree) -> Result<Tree, Error> {
        let mut value: Value = crate::api::deep_json(&super::encode_tree(&view))
            .map_err(|e| Error::option("documentTransforms", e.to_string()))?;
        let node = value
            .pointer_mut(&self.after)
            .filter(|n| n.get("value").is_some())
            .ok_or_else(|| {
                Error::option("documentTransforms", format!("no value at {}", self.after))
            })?;
        node["value"] = Value::from(self.value.clone());
        let mut next = Tree::from_value(&value)?;
        next.set_file(view.top.clone());
        Ok(next)
    }
}

/// A conformance host action that sets a heading's level after the core shift.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct SetLevelTransform {
    /// The source position after which the value is inserted.
    pub after: String,
    /// The heading level used by this edit.
    pub level: i64,
}

impl SetLevelTransform {
    /// Replace the level of the heading at `after`.
    #[must_use]
    pub fn new(after: impl Into<String>, level: i64) -> Self {
        Self {
            after: after.into(),
            level,
        }
    }
}

impl DocumentTransform for SetLevelTransform {
    fn transform(&self, view: Tree) -> Result<Tree, Error> {
        let mut value: Value = crate::api::deep_json(&super::encode_tree(&view))
            .map_err(|e| Error::option("documentTransforms", e.to_string()))?;
        let missing = || {
            Error::option(
                "documentTransforms",
                format!("no heading at {}", self.after),
            )
        };
        let heading = value.pointer_mut(&self.after).ok_or_else(missing)?;
        if heading.get("type").and_then(Value::as_str) != Some("heading") {
            return Err(missing());
        }
        heading["level"] = Value::from(self.level);
        let mut next = Tree::from_value(&value)?;
        next.set_file(view.top.clone());
        Ok(next)
    }
}
