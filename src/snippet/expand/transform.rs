//! Side tables carried across document transforms.

use super::matching::{Seen, each_seen, match_nodes};
use super::twins::{Includes, Key, first_twin};
use super::{
    AddrMap, Arena, Budget, Carrier, Finding, Guard, Node, SIDE, SlotMut, TRANSFORMING, ast, copy_scope,
    included_side, install, owned, registry_walk, spelled, with_side,
};
use std::collections::HashMap;
use std::hash::RandomState;

/// What one node carries in the side tables, kept across a document transform.
#[derive(Debug, Clone)]
struct Carried {
    carrier: Option<Carrier>,
    mark: Option<usize>,
    /// The include of the copy's definition by its place in [`Kept::includes`] from 1, 0 for the top.
    scope: Option<usize>,
}

impl Carried {
    const fn any(&self) -> bool {
        self.carrier.is_some() || self.mark.is_some() || self.scope.is_some()
    }

    /// Enters what the node at `addr` carries; `includes` holds the addresses of [`Kept::includes`] in its view.
    fn give(&self, side: &mut super::Side, addr: usize, includes: &[usize]) {
        if let Some(c) = &self.carrier {
            side.carriers.insert(addr, c.clone());
        }
        if let Some(m) = self.mark {
            side.marks.insert(addr, m);
        }
        if let Some(i) = self.scope {
            let include = i.checked_sub(1).and_then(|at| includes.get(at));
            side.scope.insert(addr, include.copied().unwrap_or(0));
        }
    }
}

/// The side tables of an expanded view by the content of its nodes, to find again in the
/// view a document transform returns: its nodes have new addresses there (C2-H-215, C2-N-092).
#[derive(Debug, Default, Clone)]
pub(crate) struct Kept {
    /// Each carrying node with what it carries and each node equal to one, in document order.
    nodes: Vec<(Seen, Carried)>,
    /// The includes of the view.
    includes: Vec<Key>,
    /// What the fingerprints and places are hashed with.
    state: RandomState,
    budget: Option<Budget>,
}

impl Kept {
    /// Whether the view holds a snippet copy.
    pub(super) fn holds_copies(&self) -> bool {
        self.nodes.iter().any(|(_, c)| c.scope.is_some())
    }
}

/// The side tables of the running render, keyed by the content of each node.
pub(crate) fn keep(nodes: &[Node<'_>]) -> Kept {
    with_side(|side| {
        let Some(side) = side else {
            return Kept::default();
        };
        let state = RandomState::new();
        let found = Includes::of(nodes, &state).found;
        let places = found.iter().zip(1..).map(|((_, addr), at)| (*addr, at));
        let includes: AddrMap<usize, usize> = places.collect();
        let mut kept = Vec::new();
        each_seen(nodes, &state, &mut |n, seen| {
            let at = n.payload_addr();
            let carried = Carried {
                carrier: side.carriers.get(&at).cloned(),
                mark: side.marks.get(&at).copied(),
                scope: side.scope.get(&at).map(|i| {
                    if *i == 0 {
                        0
                    } else {
                        includes.get(i).copied().unwrap_or(0)
                    }
                }),
            };
            kept.push((seen, carried));
        });
        Seen::with_equal(&mut kept, Carried::any);
        Kept {
            nodes: kept,
            includes: found.into_iter().map(|(key, _)| key).collect(),
            state,
            budget: side.budget,
        }
    })
}

/// Finds the kept nodes again in `nodes`, in document order, and makes their
/// side tables those of the render until the guard drops.
pub(crate) fn restore(nodes: &[Node<'_>], mut kept: Kept) -> Option<Guard> {
    restore_some(nodes, &mut kept)
}

/// [`restore`] of a part of the view; `kept` keeps the nodes that are not in it.
pub(crate) fn restore_some(nodes: &[Node<'_>], kept: &mut Kept) -> Option<Guard> {
    let mut side = included_side(nodes).unwrap_or_default();
    side.budget = kept.budget;
    if kept.nodes.is_empty() {
        return install(Some(side));
    }
    let (first, twins) = Includes::of(nodes, &kept.state).twins();
    side.twins = twins;
    let includes = kept.includes.iter().map(|key| first.get(key).copied().unwrap_or(0));
    let includes: Vec<_> = includes.collect();
    let mut addrs = Vec::new();
    let mut found = Vec::new();
    each_seen(nodes, &kept.state, &mut |n, seen| {
        addrs.push(n.payload_addr());
        found.push(seen);
    });
    let targets = match_nodes(&kept.nodes, &found);
    for (entry, targets) in std::mem::take(&mut kept.nodes).into_iter().zip(targets) {
        for addr in targets.iter().filter_map(|at| addrs.get(*at)) {
            entry.1.give(&mut side, *addr, &includes);
        }
        if targets.is_empty() {
            kept.nodes.push(entry);
        }
    }
    install(Some(side))
}

/// The side tables of the rendered view of `node`, for the copies of its nodes a renderer returns.
pub(crate) fn keep_rendered(node: &Node<'_>) -> Kept {
    keep(std::slice::from_ref(node))
}

/// Runs the document transforms of a view with its side tables in reach of [`copy_files`].
pub(crate) fn transforming<T>(kept: &mut Kept, run: impl FnOnce() -> T) -> T {
    let outer = TRANSFORMING.replace(std::mem::take(kept));
    let out = run();
    *kept = TRANSFORMING.replace(outer);
    out
}

/// Whether the view the running document transforms read holds a snippet copy.
pub(crate) fn has_copies() -> bool {
    TRANSFORMING.with_borrow(Kept::holds_copies)
}

/// C2-N-092: the file of each snippet copy in a view the document transforms
/// read, by the place of the copy in a pre-order walk. The includes count from 1.
pub(crate) fn copy_files(view: &owned::Document) -> HashMap<usize, usize> {
    let kept = TRANSFORMING.with_borrow(Clone::clone);
    let arena = Arena::new();
    let doc = view.in_arena(&arena);
    let _guard = restore(doc.children, kept);
    let mut places = Places::default();
    for n in &*doc.children {
        places.walk(n);
    }
    let Places {
        copies, includes, ..
    } = places;
    copies
        .into_iter()
        .map(|(place, include)| (place, includes.get(&include).copied().unwrap_or(0)))
        .collect()
}

/// The places of the copies and the numbers of the includes in a pre-order walk without fallbacks.
#[derive(Default)]
struct Places {
    next: usize,
    numbers: usize,
    copies: Vec<(usize, usize)>,
    includes: AddrMap<usize, usize>,
}

impl Places {
    fn walk(&mut self, n: &Node<'_>) {
        if let Some(include) = copy_scope(n) {
            self.copies.push((self.next, include));
        }
        self.next += 1;
        match n {
            Node::Include(_) => {
                self.numbers += 1;
                let number = self.numbers;
                self.includes.entry(first_twin(n.payload_addr())).or_insert(number);
                n.for_each_child(&mut |c| self.walk(c));
            }
            Node::BlockExtension(e) => self.extension(&*e.children, e.slots.as_deref()),
            Node::InlineExtension(e) => self.extension(&*e.children, e.slots.as_deref()),
            _ => n.for_each_child(&mut |c| self.walk(c)),
        }
    }

    /// The slots after the children; a fallback holds the same content again.
    fn extension<'a>(&mut self, children: &[Node<'a>], slots: Option<&[ast::ExtensionSlot<'a>]>) {
        let slots = slots.into_iter().flatten().flat_map(|slot| &*slot.nodes);
        children.iter().chain(slots).for_each(|c| self.walk(c));
    }
}

/// What tells a definition a document transform kept from one it added: its
/// position, or for a definition without one its JSON (C2-N-095).
fn definition_key(d: &ast::SnippetDefinition<'_>) -> String {
    match d.pos {
        Some(p) => format!("{}:{}:{}", p.start_line, p.start_offset, p.end_offset),
        None => serde_json::to_string(d).unwrap_or_default(),
    }
}

/// Gives the node a claim put in place of the one at `from` its mark (C2-H-215).
pub(crate) fn keep_mark(from: usize, claimed: &Node<'_>) {
    SIDE.with_borrow_mut(|side| {
        let Some(side) = side else { return };
        if let Some(mark) = side.marks.get(&from).copied() {
            side.marks.insert(claimed.payload_addr(), mark);
        }
    });
}

/// The keys of the definitions a document transform receives.
pub(crate) fn definition_marks(nodes: &[Node<'_>]) -> std::collections::HashSet<String> {
    let mut out = std::collections::HashSet::new();
    registry_walk(nodes, 0, None, &mut |d, _, _| {
        out.insert(definition_key(d));
    });
    out
}

/// C2-N-095: in a view a document transform returned, a snippet use is
/// written as its source text and a definition the transform added enters no
/// registry; each reports `snippet-unexpanded-transform`.
pub(crate) fn refuse_transformed<'a>(
    doc: &mut ast::Document<'a>,
    arena: &'a Arena,
    authored: &std::collections::HashSet<String>,
) -> Vec<Finding> {
    let mut found = Vec::new();
    refuse_list(doc.children, arena, authored, true, &mut found);
    found
}

fn refuse_list<'a>(
    list: &mut [Node<'a>],
    arena: &'a Arena,
    authored: &std::collections::HashSet<String>,
    top: bool,
    found: &mut Vec<Finding>,
) {
    for n in list.iter_mut() {
        refuse_node(n, arena, authored, top, found);
    }
}

fn refuse_node<'a>(
    n: &mut Node<'a>,
    arena: &'a Arena,
    authored: &std::collections::HashSet<String>,
    top: bool,
    found: &mut Vec<Finding>,
) {
    let finding = |addr| Finding {
        code: "snippet-unexpanded-transform",
        name: String::new(),
        pos: None,
        file: None,
        addr,
        limit: None,
    };
    match n {
        Node::SnippetUse(u) => {
            let out = spelled(arena, u.name, u.mode == ast::SnippetUseMode::Block, u.pos);
            found.push(finding(out.payload_addr()));
            *n = out;
        }
        Node::SnippetDefinition(d) => {
            let kept = authored.contains(&definition_key(d));
            if !top || !kept {
                found.push(finding(n.payload_addr()));
            }
        }
        Node::Include(i) => {
            if let Some(children) = &mut i.children {
                refuse_list(children, arena, authored, true, found);
            }
        }
        _ => n.for_each_slot_mut(&mut |slot| match slot {
            SlotMut::List(l) => refuse_list(l, arena, authored, false, found),
            SlotMut::One(c) => refuse_node(c, arena, authored, false, found),
            SlotMut::Json(..) => {}
        }),
    }
}
