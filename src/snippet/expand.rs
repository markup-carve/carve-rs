//! C2-N-090 to C2-N-096: the snippet registry and the one expansion pass over
//! the render's own tree, after includes and before resolution and document
//! transforms. What the pass leaves for resolution and the renderer (the
//! carriers, the note marks, the scope of each copy and the budget left) is
//! kept by the address of each node's own struct while the render runs.

mod caption;
mod copying;
mod core_form;
mod extension;
mod fingerprint;
mod transform;
mod work;
pub(crate) use copying::copy_cost;
use copying::{Copy, is_node};
pub(crate) use transform::*;
use work::json_holds_note;

use super::origin::{Origin, UseSite};
use crate::Arena;
use crate::ast::{self, Node, Pos, SlotMut, owned};
use crate::hash::AddrMap;
use serde_json::{Map, Value};
use std::cell::{Cell, RefCell};

/// C2-H-215: what the carriers of one expanded use say.
#[derive(Debug, Clone)]
pub(crate) struct Carrier {
    pub n: usize,
    pub block: bool,
    pub name: String,
    pub include: bool,
}

/// The derived-text budget after the pass, which the renderer goes on from (C2-N-094).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Budget {
    pub bytes: usize,
    pub left: usize,
    pub reported: bool,
}

/// The side tables of one expanded render.
#[derive(Debug, Default)]
pub(crate) struct Side {
    pub carriers: AddrMap<usize, Carrier>,
    /// The `N` of the innermost expanded use around each copied note reference and link.
    pub marks: AddrMap<usize, usize>,
    /// The root nodes of each copy: the include whose file holds the definition, 0 for the top.
    pub scope: AddrMap<usize, usize>,
    /// The definitions of included files, which a roundtrip template marks.
    pub included_defs: crate::hash::AddrSet<usize>,
    pub budget: Option<Budget>,
    /// Provenance belongs only to a requested render view, never to the interchange tree.
    pub origins: AddrMap<usize, crate::api::RenderOrigin>,
    /// Where the items of each list the pass built stand in the authored tree (C2-A-173).
    pub kept: super::origin::Kept,
}

thread_local! {
    static SIDE: RefCell<Option<Side>> = const { RefCell::new(None) };
    /// The side tables of the view the running document transforms read.
    static TRANSFORMING: RefCell<Kept> = RefCell::default();
    static LIMITS: Cell<Limits> = const { Cell::new(Limits { depth: None, nodes: None, derived: None }) };
}

/// The limits a conformance case lowers through `host.limits`; never a Carve option (C2-H-201).
#[doc(hidden)]
#[derive(Debug, Clone, Copy, Default)]
pub struct Limits {
    pub depth: Option<usize>,
    pub nodes: Option<usize>,
    pub derived: Option<usize>,
}

/// Runs `run` with the lowered limits of one conformance case. Test-only.
#[doc(hidden)]
pub fn with_limits<T>(limits: Limits, run: impl FnOnce() -> T) -> T {
    let _restore = crate::scoped::set(&LIMITS, limits);
    run()
}

/// The limits in force on this thread.
pub(crate) fn limits() -> Limits {
    LIMITS.get()
}

/// The derived-text budget a conformance case lowered, if any.
pub(crate) fn test_derived_bytes() -> Option<usize> {
    LIMITS.with(Cell::get).derived
}

/// Reads the side tables of the running render.
pub(crate) fn with_side<R>(f: impl FnOnce(Option<&Side>) -> R) -> R {
    SIDE.with(|s| f(s.borrow().as_ref()))
}

/// The include whose file holds the definition `n` is a copy of, 0 for the top level.
pub(crate) fn copy_scope(n: &Node<'_>) -> Option<usize> {
    SIDE.with(|s| {
        s.borrow()
            .as_ref()
            .and_then(|side| side.scope.get(&n.payload_addr()).copied())
    })
}

/// Holds the side tables for one render; they go when it drops.
#[must_use]
pub(crate) struct Guard(Option<Option<Side>>);

impl Drop for Guard {
    fn drop(&mut self) {
        if let Some(before) = self.0.take() {
            SIDE.with(|s| *s.borrow_mut() = before);
        }
    }
}

/// A use the pass did not expand (C2-N-093, C2-N-094).
#[derive(Debug, Clone)]
pub(crate) struct Finding {
    pub code: &'static str,
    pub name: String,
    pub pos: Option<Pos>,
    pub file: Option<String>,
    /// The node that stands in place of the use, by [`Node::payload_addr`].
    pub addr: usize,
    pub limit: Option<usize>,
}

impl Finding {
    pub(crate) fn diagnostic(&self) -> crate::diagnostic::Diagnostic {
        let limit = self.limit.map(|l| l.to_string()).unwrap_or_default();
        let mut values = vec![("name", self.name.as_str())];
        if self.limit.is_some() {
            values.push(("limit", limit.as_str()));
        }
        crate::diagnostic::Diagnostic::new(self.code, &values, self.file.as_deref(), self.pos)
    }
}

/// One winning definition: its value as tree JSON, and the include whose file holds it (0 for the top).
struct Entry {
    children: Vec<Value>,
    attrs: Option<owned::Attrs>,
    include: usize,
    file: Option<String>,
    /// The definition's payload address, which its copies stand for (C2-A-173).
    def: usize,
    /// The copy, made at the first use: every copy of a definition is alike.
    copy: Option<Copied>,
    /// The copy for a use in a fallback (C2-X-022).
    core_copy: Option<Copied>,
}

/// The nodes of a copy with their count and their bytes (C2-N-094).
struct Copied {
    nodes: Vec<owned::Node>,
    count: usize,
    bytes: usize,
    /// For each node of a core copy the definition child it comes from.
    from: Option<Vec<usize>>,
}

/// C2-N-090: the definitions of the expanded tree in document order; a later
/// definition of a name is passed to `duplicate` with its file.
pub(crate) fn registry_walk<'a>(
    nodes: &[Node<'a>],
    include: usize,
    file: Option<&'a str>,
    f: &mut dyn FnMut(&ast::SnippetDefinition<'a>, usize, Option<&'a str>),
) {
    for n in nodes {
        match n {
            Node::SnippetDefinition(d) => f(d, include, file),
            Node::Include(i) => {
                if let Some(children) = i.children.as_deref() {
                    registry_walk(children, n.payload_addr(), i.file.or(file), f);
                }
            }
            _ if crate::include::holds_blocks(n) => {
                for c in crate::resolve::order::slots(n) {
                    registry_walk(std::slice::from_ref(c), include, file, f);
                }
            }
            _ => {}
        }
    }
}

/// Whether `nodes` hold a snippet use anywhere, the named slots of an extension included.
pub(crate) fn holds_use(nodes: &[Node<'_>]) -> bool {
    nodes.iter().any(|n| {
        let slots = match n {
            Node::SnippetUse(_) => return true,
            Node::BlockExtension(e) => e.slots.as_deref(),
            Node::InlineExtension(e) => e.slots.as_deref(),
            _ => None,
        };
        if slots.into_iter().flatten().any(|slot| holds_use(slot.nodes)) {
            return true;
        }
        let mut found = false;
        n.for_each_child(&mut |c| found = found || holds_use(std::slice::from_ref(c)));
        found
    })
}

fn json_holds_use(value: &Value) -> bool {
    match value {
        Value::Array(items) => items.iter().any(json_holds_use),
        Value::Object(fields) => {
            fields.get("type").and_then(Value::as_str) == Some("snippet_use")
                || fields.values().any(json_holds_use)
        }
        _ => false,
    }
}

pub(crate) const NODE_COST: usize = 32;

/// The settings the pass reads.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Settings {
    pub roundtrip: bool,
    /// The source length the budget is drawn from (C2-N-094).
    pub source_len: usize,
    pub tree: TreeKind,
    /// Only the public render-view call tracks admitted copy roots.
    pub origins: bool,
    /// Keep authored paths for findings on the render view.
    pub paths: PathMode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TreeKind {
    /// The parser recorded whether this arena contains uses.
    Parsed,
    /// Render a supplied tree without materializing another owned view.
    Supplied,
    /// Return the expanded tree, including fallback captions, to the caller.
    OwnedView,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PathMode {
    Skip,
    Keep,
}

struct Pass<'a, 'p> {
    arena: &'a Arena,
    entries: Vec<Entry>,
    names: std::collections::HashMap<String, usize>,
    stack: Vec<usize>,
    depth: usize,
    limit: usize,
    total: usize,
    budget: Budget,
    admitted: usize,
    /// The uses of the copy being planned, each with whether it stands in a fallback.
    planning: Option<Vec<(ast::SnippetUse<'a>, bool)>>,
    /// Whether the walk is in the fallback of an extension.
    core: bool,
    declared: crate::ast::extension::DeclaredSlots,
    ready: std::collections::VecDeque<work::Placement<'a>>,
    settings: Settings,
    captions: AddrMap<usize, caption::Source>,
    mirrors: caption::Mirrors<'a>,
    findings: &'p mut Vec<Finding>,
    side: Side,
    file: Option<String>,
    /// The origins of the nodes the last unwrapped copy placed.
    placed: Option<Vec<Origin>>,
}

/// The bytes of the wrapper a copy gets: its type and its attributes (C2-N-094).
fn wrapper_bytes(block: bool, attrs: Option<&owned::Attrs>) -> usize {
    let ty = if block { "paragraph" } else { "span" };
    ty.len()
        + attrs.map_or(0, |a| {
            a.classes.iter().map(String::len).sum::<usize>()
                + a.key_values
                    .iter()
                    .map(|(k, v)| k.len() + v.len())
                    .sum::<usize>()
        })
}

/// C2-N-093: the use written as its source spelling.
fn spelled<'a>(arena: &'a Arena, name: &str, block: bool, pos: Option<Pos>) -> Node<'a> {
    let text = Node::Text(arena.alloc(ast::Text {
        value: arena.str(&super::spelling(name)),
        pos,
        ..Default::default()
    }));
    if !block {
        return text;
    }
    Node::Paragraph(arena.alloc(ast::Paragraph {
        children: arena.one(text),
        pos,
        ..Default::default()
    }))
}

impl<'a> Pass<'a, '_> {
    /// C2-N-093: the code of a use that is not expanded and its limit, or the index of its definition.
    fn refusal(&self, name: &str) -> Result<usize, (&'static str, Option<usize>)> {
        let &index = self.names.get(name).ok_or(("snippet-unresolved", None))?;
        if self.stack.contains(&index) {
            return Err(("snippet-cycle", None));
        }
        if self.stack.len() + 1 > self.depth {
            return Err(("snippet-depth", Some(self.depth)));
        }
        Ok(index)
    }

    /// C2-N-094: whether the node and text budgets admit `count` nodes and `bytes`;
    /// where not, the code to report and its limit, `None` for a budget already reported.
    fn admits(&mut self, count: usize, bytes: usize) -> Result<(), Option<(&'static str, usize)>> {
        if self.total + count > self.limit {
            return Err(Some(("snippet-node-budget", self.limit)));
        }
        let cost = NODE_COST * count + bytes;
        if cost > self.budget.left {
            if self.budget.reported {
                return Err(None);
            }
            self.budget.reported = true;
            return Err(Some(("derived-text-budget", self.budget.bytes)));
        }
        self.total += count;
        self.budget.left -= cost;
        Ok(())
    }

    /// C2-H-215: whether `n` renders as exactly one element that takes the carriers. A link
    /// does where no note mark moves out behind it, a use inside it read through its definition.
    fn renders_as_one(&self, n: &Node<'_>) -> bool {
        match n {
            Node::Emphasis(_)
            | Node::Strong(_)
            | Node::Underline(_)
            | Node::Strike(_)
            | Node::Highlight(_)
            | Node::Superscript(_)
            | Node::Subscript(_)
            | Node::Insert(_)
            | Node::Delete(_)
            | Node::Span(_)
            | Node::Code(_)
            | Node::Autolink(_) => true,
            Node::Link(_) => serde_json::to_value(n)
                .is_ok_and(|v| !json_holds_note(&v, &self.names, &self.entries)),
            _ => false,
        }
    }

    /// C2-H-215: whether a copy carries the carriers on its one element, and whether it gets a wrapper.
    fn shape(&self, block: bool, attrs: bool, nodes: &[Node<'_>]) -> (bool, bool) {
        let single = !block
            && !attrs
            && self.settings.roundtrip
            && matches!(nodes, [n] if self.renders_as_one(n));
        (
            single,
            block || attrs || (self.settings.roundtrip && !single),
        )
    }

    /// A use the budgets do not admit, reported unless the text budget was reported already.
    fn refuse_budget(
        &mut self,
        u: &ast::SnippetUse<'a>,
        pos: Option<Pos>,
        code: Option<(&'static str, usize)>,
    ) -> Node<'a> {
        if let Some((code, limit)) = code {
            return self.refuse_at(u, pos, code, Some(limit));
        }
        let own = if self.stack.is_empty() { pos } else { None };
        spelled(
            self.arena,
            u.name,
            u.mode == ast::SnippetUseMode::Block,
            own,
        )
    }

    /// The nodes of a copy without a wrapper; one element that renders alone takes the carriers.
    fn unwrapped(
        &mut self,
        slice: &mut [Node<'a>],
        single: bool,
        carrier: Carrier,
    ) -> Vec<Node<'a>> {
        self.placed = self.side.kept.take(slice);
        let out: Vec<Node<'a>> = slice.iter_mut().map(|c| take(self.arena, c)).collect();
        if single && let Some(first) = out.first() {
            self.side.carriers.insert(first.payload_addr(), carrier);
        }
        out
    }

    /// The paragraph of a block use, or the span of an inline use with attributes or carriers.
    fn wrapper(
        &mut self,
        children: &'a mut [Node<'a>],
        block: bool,
        pos: Option<Pos>,
        attrs: Option<&owned::Attrs>,
        carrier: Carrier,
    ) -> Node<'a> {
        let at = attrs.map(|a| &*self.arena.alloc(a.in_arena(self.arena)));
        let wrapper = if block {
            // C2-H-214: the paragraph of a block use is the use's own element and carries its line.
            Node::Paragraph(self.arena.alloc(ast::Paragraph {
                children,
                attrs: at,
                pos,
                ..Default::default()
            }))
        } else {
            Node::Span(self.arena.alloc(ast::Span {
                children,
                attrs: at,
                ..Default::default()
            }))
        };
        if self.settings.roundtrip {
            self.side.carriers.insert(wrapper.payload_addr(), carrier);
        }
        wrapper
    }

    fn refuse_at(
        &mut self,
        u: &ast::SnippetUse<'a>,
        pos: Option<Pos>,
        code: &'static str,
        limit: Option<usize>,
    ) -> Node<'a> {
        let own = if self.stack.is_empty() { pos } else { None };
        let out = spelled(
            self.arena,
            u.name,
            u.mode == ast::SnippetUseMode::Block,
            own,
        );
        let source = self.captions.get(&std::ptr::from_ref(u).addr());
        self.findings.push(Finding {
            code,
            name: u.name.to_string(),
            pos: source.map_or(pos, |s| s.pos),
            file: source.map_or(&self.file, |s| &s.file).clone(),
            addr: source.map_or_else(|| out.payload_addr(), |s| s.addr),
            limit,
        });
        out
    }

    /// Expand node lists inside schema-declared JSON slots in the same pass.
    /// These slots are opaque to the generated typed child walker.
    fn walk_json(&mut self, value: &mut Value) {
        match value {
            Value::Array(items) => {
                if !items.is_empty() && items.iter().all(is_node) {
                    let parsed: Result<Vec<owned::Node>, _> = items
                        .iter()
                        .cloned()
                        .map(crate::ast::owned::from_value)
                        .collect();
                    if let Ok(parsed) = parsed {
                        let nodes = parsed.into_iter().map(|n| n.in_arena(self.arena));
                        let mut slice = self.arena.fill(nodes);
                        self.walk_list(&mut slice);
                        if self.planning.is_some() {
                            return;
                        }
                        let mut rendered = Vec::with_capacity(slice.len());
                        for node in slice.iter() {
                            let Ok(mut value) = serde_json::to_value(node) else {
                                return;
                            };
                            crate::api::render_view::stamp_node(
                                node,
                                &mut value,
                                &self.side.origins,
                            );
                            rendered.push(value);
                        }
                        *items = rendered;
                        return;
                    }
                }
                for item in items {
                    self.walk_json(item);
                }
            }
            Value::Object(fields) => {
                for item in fields.values_mut() {
                    self.walk_json(item);
                }
            }
            _ => {}
        }
    }

    fn walk_json_path(&mut self, value: &mut Value, path: &[&str]) {
        let Some((head, tail)) = path.split_first() else {
            self.walk_json(value);
            return;
        };
        if *head == "*" {
            match value {
                Value::Array(items) => {
                    for item in items {
                        self.walk_json_path(item, tail);
                    }
                }
                Value::Object(fields) => {
                    for item in fields.values_mut() {
                        self.walk_json_path(item, tail);
                    }
                }
                _ => {}
            }
        } else if let Some(next) = value.get_mut(*head) {
            self.walk_json_path(next, tail);
        }
    }

    #[allow(clippy::mut_mut)] // a list with a use is rebuilt into a new arena slice
    fn walk_list(&mut self, list: &mut &'a mut [Node<'a>]) {
        if self.planning.is_some() {
            for n in list.iter_mut() {
                self.plan_node(n);
            }
            return;
        }
        if !list.iter().any(|n| matches!(n, Node::SnippetUse(_))) {
            for n in list.iter_mut() {
                self.walk_node(n);
            }
            return;
        }
        if !self.keeps_origins() {
            self.walk_list_without_paths(list);
            return;
        }
        let before = self.side.kept.take(list);
        let mut out = Vec::with_capacity(list.len());
        let mut origins = Vec::with_capacity(list.len());
        for (i, n) in list.iter_mut().enumerate() {
            let own = before
                .as_ref()
                .and_then(|b| b.get(i).copied())
                .unwrap_or(Origin::Authored(i));
            if let Node::SnippetUse(u) = n {
                let used = self.used_origin(own, u.pos);
                let placed = self.place_use(u);
                // A wrapper or a spelled use stands for the use; an unwrapped copy for its definition.
                match self.placed.take() {
                    Some(from) if from.len() == placed.len() => origins.extend(from),
                    _ => origins.extend(placed.iter().map(|_| used)),
                }
                out.extend(placed);
            } else {
                self.walk_node(n);
                out.push(take(self.arena, n));
                origins.push(own);
            }
        }
        *list = self.arena.fill(out.into_iter());
        self.side.kept.set(list, origins);
    }

    /// Expand a render that has no finding to place in the authored tree yet.
    #[allow(clippy::mut_mut)] // the expanded list replaces the arena slice
    fn walk_list_without_paths(&mut self, list: &mut &'a mut [Node<'a>]) {
        let mut out = Vec::with_capacity(list.len());
        for n in list.iter_mut() {
            if let Node::SnippetUse(u) = n {
                out.extend(self.place_use(u));
            } else {
                self.walk_node(n);
                out.push(take(self.arena, n));
            }
        }
        *list = self.arena.fill(out.into_iter());
    }

    /// What a wrapper or spelled text in place of a use with origin `own` stands for.
    fn used_origin(&mut self, own: Origin, pos: Option<Pos>) -> Origin {
        match own {
            Origin::Authored(index) => {
                let file = self.file.as_deref().map(|f| self.side.kept.file_index(f));
                let site = UseSite { pos, file };
                Origin::Used { index, site }
            }
            other => other,
        }
    }

    /// A render view tracks its own provenance; only a render keeps the authored places.
    fn keeps_origins(&self) -> bool {
        !self.settings.origins && self.settings.paths == PathMode::Keep
    }

    fn walk_node(&mut self, n: &mut Node<'a>) {
        match n {
            Node::SnippetDefinition(_) => {}
            Node::Include(i) => {
                let file = i.file.map(str::to_string);
                if let Some(children) = &mut i.children {
                    if let Some(original) = i.caption.as_deref() {
                        self.match_caption(original, children);
                    }
                    let outer = std::mem::replace(&mut self.file, file);
                    self.walk_list(children);
                    self.file = outer;
                    if let Some(original) = i.caption.as_deref_mut()
                        && self.settings.tree == TreeKind::OwnedView
                    {
                        self.walk_node(original);
                    }
                } else if let Some(caption) = &mut i.caption {
                    self.walk_node(caption);
                }
                self.walk_json_field(&mut i.metadata, "include", "metadata");
            }
            Node::BlockExtension(e) => self.walk_block_extension(e),
            Node::InlineExtension(e) => self.walk_inline_extension(e),
            _ => {
                let ty = n.type_name();
                let addr = n.payload_addr();
                n.for_each_slot_mut(&mut |slot| match slot {
                    SlotMut::List(l) => self.walk_list(l),
                    SlotMut::One(c) => self.walk_node(c),
                    SlotMut::Json(..) => self.mirror_field(addr, slot, ty),
                });
            }
        }
    }

    fn walk_json_field(&mut self, field: &mut Option<&'a Value>, ty: &str, root: &str) {
        if !self.settings.origins {
            return;
        }
        if let Some(value) = field.as_ref() {
            let mut copy = (**value).clone();
            let rows = crate::api::render_view::slot_rows();
            let slots = rows.get("nodes").and_then(|nodes| nodes.get(ty));
            for path in slots.and_then(Value::as_array).into_iter().flatten() {
                let Some(path) = path.as_str().and_then(|path| path.strip_prefix(root)) else {
                    continue;
                };
                let Some(path) = path.strip_prefix('.') else {
                    continue;
                };
                let parts: Vec<_> = path.split('.').collect();
                self.walk_json_path(&mut copy, &parts);
            }
            if self.planning.is_none() {
                *field = Some(self.arena.alloc(copy));
            }
        }
    }
}

fn take<'a>(arena: &'a Arena, n: &mut Node<'a>) -> Node<'a> {
    std::mem::replace(n, Node::SoftBreak(arena.alloc(ast::SoftBreak::default())))
}

/// The derived-text budget of a render (C2-N-094).
pub(crate) fn budget_of(source_len: usize) -> usize {
    test_derived_bytes().unwrap_or_else(|| {
        crate::tables::DERIVED_TEXT_BYTES
            .max(source_len.saturating_mul(crate::tables::DERIVED_TEXT_FACTOR))
    })
}

struct Registry {
    entries: Vec<Entry>,
    names: std::collections::HashMap<String, usize>,
    included_defs: crate::hash::AddrSet<usize>,
}

impl Registry {
    fn collect(nodes: &[Node<'_>]) -> Self {
        let mut entries = Vec::new();
        let mut names = std::collections::HashMap::new();
        let mut included_defs = crate::hash::AddrSet::default();
        registry_walk(nodes, 0, None, &mut |d, include, file| {
            if include != 0 {
                included_defs.insert(std::ptr::from_ref(d).addr());
            }
            if names.contains_key(d.name) {
                return;
            }
            names.insert(d.name.to_string(), entries.len());
            entries.push(Entry {
                children: d
                    .children
                    .iter()
                    .filter_map(|c| serde_json::to_value(c).ok())
                    .collect(),
                attrs: d.attrs.map(ast::Attrs::owned),
                include,
                file: file.map(str::to_string),
                def: std::ptr::from_ref(d).addr(),
                copy: None,
                core_copy: None,
            });
        });
        Self {
            entries,
            names,
            included_defs,
        }
    }
}

/// C2-N-091: expands the snippet uses of `doc` in place, which must be the
/// render's own tree. The side tables stay for the render while the guard lives.
pub(crate) fn expand<'a>(
    doc: &mut ast::Document<'a>,
    arena: &'a Arena,
    settings: Settings,
    findings: &mut Vec<Finding>,
) -> Option<Guard> {
    let uses = if settings.tree == TreeKind::Parsed {
        arena.has_snippet_use()
    } else {
        holds_use(doc.children)
    } || (settings.origins
        && serde_json::to_value(&*doc).is_ok_and(|v| json_holds_use(&v)));
    if !uses {
        // C2-H-216: a template still marks the definitions of an included file.
        return settings
            .roundtrip
            .then(|| install(included_side(doc.children)))
            .flatten();
    }
    let Registry {
        entries,
        names,
        included_defs,
    } = Registry::collect(doc.children);
    let budget = budget_of(settings.source_len);
    let limits = LIMITS.with(Cell::get);
    let mut pass = Pass {
        arena,
        entries,
        names,
        stack: Vec::new(),
        depth: limits.depth.unwrap_or(crate::tables::SNIPPET_DEPTH),
        limit: limits.nodes.unwrap_or(crate::tables::SNIPPET_NODES),
        total: 0,
        budget: Budget {
            bytes: budget,
            left: budget,
            reported: false,
        },
        admitted: 0,
        captions: AddrMap::default(),
        mirrors: caption::Mirrors::default(),
        planning: None,
        core: false,
        declared: crate::ast::extension::DeclaredSlots::of(doc.extensions),
        ready: std::collections::VecDeque::new(),
        settings,
        findings,
        side: Side::default(),
        file: None,
        placed: None,
    };
    pass.walk_list(&mut doc.children);
    pass.walk_json_field(&mut doc.metadata, "document", "metadata");
    let mut side = pass.side;
    side.budget = Some(pass.budget);
    side.included_defs = included_defs;
    install(Some(side))
}

/// The side tables of a render that expanded no use: the definitions of included files.
fn included_side(nodes: &[Node<'_>]) -> Option<Side> {
    let mut side = Side::default();
    registry_walk(nodes, 0, None, &mut |d, include, _| {
        if include != 0 {
            side.included_defs.insert(std::ptr::from_ref(d).addr());
        }
    });
    (!side.included_defs.is_empty()).then_some(side)
}

/// Makes `side` the side tables of the running render until the guard drops.
fn install(side: Option<Side>) -> Option<Guard> {
    let side = side?;
    let before = SIDE.with(|s| s.borrow_mut().replace(side));
    Some(Guard(Some(before)))
}
