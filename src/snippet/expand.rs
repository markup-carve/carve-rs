//! C2-N-090 to C2-N-096: the snippet registry and the one expansion pass over
//! the render's own tree, after includes and before resolution and document
//! transforms. What the pass leaves for resolution and the renderer (the
//! carriers, the note marks, the scope of each copy and the budget left) is
//! kept by the address of each node's own struct while the render runs.

mod caption;
mod copying;
pub(crate) mod core_form;
mod extension;
mod files;
mod fingerprint;
mod matching;
mod moved;
mod naming;
mod scopes;
mod transform;
mod twins;
mod walk;
mod work;
pub(crate) use copying::copy_cost;
use copying::{Copy, is_node};
use extension::Copied;
pub(crate) use files::Named;
pub(crate) use naming::name_copies;
pub(crate) use transform::*;
pub(crate) use twins::first_twin;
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
    /// The `N` of the innermost expanded use around each copied note reference, link and extension.
    pub marks: AddrMap<usize, usize>,
    /// The root nodes of each copy: the include whose file holds the definition, 0 for the top.
    pub scope: AddrMap<usize, usize>,
    /// The root nodes of the copies in a view that left its arena, where the nodes name their files themselves.
    pub copies: crate::hash::AddrSet<usize>,
    /// The first include for each further one that a claim made of it.
    pub twins: AddrMap<usize, usize>,
    /// Whether the view holds an extension node, whose renderer gets its nodes as JSON.
    pub extensions: bool,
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

/// The derived-text budget of the running render, for a thread that goes on with it.
pub(crate) fn budget() -> Option<Budget> {
    with_side(|side| side.and_then(|side| side.budget))
}

/// Runs `f` with `budget`, which a render in it inherits.
pub(crate) fn with_budget<T>(budget: Option<Budget>, f: impl FnOnce() -> T) -> T {
    let _side = install(budget.map(|budget| Side {
        budget: Some(budget),
        ..Side::default()
    }));
    f()
}

/// The [`first_twin`] of the include whose file holds the definition `n` is a copy of, 0 for the top level.
pub(crate) fn copy_scope(n: &Node<'_>) -> Option<usize> {
    SIDE.with(|s| {
        s.borrow()
            .as_ref()
            .and_then(|side| {
                let include = side.scope.get(&n.payload_addr())?;
                Some(side.twins.get(include).unwrap_or(include))
            })
            .copied()
    })
}

/// Whether the view whose snippets were expanded holds an extension node.
pub(crate) fn holds_extension() -> bool {
    with_side(|side| side.is_some_and(|side| side.extensions))
}

/// Whether `n` is the root of a snippet copy in a view that left its arena.
pub(crate) fn is_copy(n: &Node<'_>) -> bool {
    with_side(|side| side.is_some_and(|side| side.copies.contains(&n.payload_addr())))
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

/// C2-N-090: the definitions of the expanded tree in document order; a later
/// definition of a name is passed to `duplicate` with its file.
pub(crate) fn registry_walk<'a>(
    nodes: &[Node<'a>],
    include: usize,
    file: Option<&'a str>,
    f: &mut dyn FnMut(&ast::SnippetDefinition<'a>, usize, Option<&'a str>),
) {
    let mut walk = crate::resolve::walk::Slots::new(nodes, (include, file));
    while let Some((n, (include, file))) = walk.next() {
        match n {
            Node::SnippetDefinition(d) => f(d, include, file),
            Node::Include(i) => {
                if let Some(children) = i.children.as_deref() {
                    walk.push(children, (n.payload_addr(), i.file.or(file)));
                }
            }
            _ if crate::include::holds_blocks(n) => walk.structural(n, (include, file)),
            _ => {}
        }
    }
}

/// Whether `nodes` hold a snippet use anywhere, the named slots of an extension included.
pub(crate) fn holds_use(nodes: &[Node<'_>]) -> bool {
    let mut open: Vec<&Node<'_>> = nodes.iter().collect();
    while let Some(n) = open.pop() {
        let slots = match n {
            Node::SnippetUse(_) => return true,
            Node::BlockExtension(e) => e.slots.as_deref(),
            Node::InlineExtension(e) => e.slots.as_deref(),
            _ => None,
        };
        open.extend(slots.into_iter().flatten().flat_map(|slot| slot.nodes.iter()));
        n.for_each_child(&mut |c| open.push(c));
    }
    false
}

fn json_holds_use(value: &Value) -> bool {
    crate::view::json_any(
        value,
        &|found: &mut bool, key, v| *found |= key == "type" && v.as_str() == Some("snippet_use"),
        &|found| *found,
    )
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
    /// Whether an extension of the view has a fallback.
    fallbacks: bool,
    declared: crate::ast::extension::DeclaredSlots,
    scopes: scopes::Scopes,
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
                        let nodes = parsed.into_iter().map(|n| n.in_arena_deep(self.arena));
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
                *field = Some(self.arena.json(copy));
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
}

impl Registry {
    fn collect(nodes: &[Node<'_>]) -> Self {
        let mut entries = Vec::new();
        let mut names = std::collections::HashMap::new();
        registry_walk(nodes, 0, None, &mut |d, include, file| {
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
        Self { entries, names }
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
        && ast::owned::arena_to_value(doc).is_ok_and(|v| json_holds_use(&v)));
    if !uses {
        // C2-H-216: a template still marks the definitions of an included file.
        return settings
            .roundtrip
            .then(|| install(included_side(doc.children)))
            .flatten();
    }
    let Registry { entries, names } = Registry::collect(doc.children);
    let included_defs = included_definitions(doc.children, settings.roundtrip);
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
        fallbacks: false,
        declared: crate::ast::extension::DeclaredSlots::of(doc.extensions),
        scopes: scopes::Scopes::collect(doc.children),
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
    if pass.fallbacks && !side.scope.is_empty() {
        side.twins = twins::twins(doc.children);
    }
    install(Some(side))
}

/// The definitions of included files, those in the slots of an extension too. Only a template reads them.
fn included_definitions(nodes: &[Node<'_>], roundtrip: bool) -> crate::hash::AddrSet<usize> {
    let mut found = crate::hash::AddrSet::default();
    if !roundtrip {
        return found;
    }
    let mut walk = crate::ast::preorder::Walk::new(nodes, false);
    while let Some((n, included)) = walk.next() {
        match n {
            Node::SnippetDefinition(_) if included => {
                found.insert(n.payload_addr());
            }
            Node::Include(i) => walk.list(i.children.as_deref().unwrap_or_default(), true),
            _ if crate::include::holds_blocks(n) => {
                walk.enter(n, crate::ast::preorder::View::All, &included);
            }
            _ => {}
        }
    }
    found
}

/// The side tables of a render that expanded no use: the definitions of included files.
fn included_side(nodes: &[Node<'_>]) -> Option<Side> {
    let side = Side {
        included_defs: included_definitions(nodes, true),
        ..Side::default()
    };
    (!side.included_defs.is_empty()).then_some(side)
}

/// Makes `side` the side tables of the running render until the guard drops.
fn install(side: Option<Side>) -> Option<Guard> {
    let side = side?;
    let before = SIDE.with(|s| s.borrow_mut().replace(side));
    Some(Guard(Some(before)))
}
