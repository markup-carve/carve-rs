//! Side tables carried across document transforms.

use super::files::Named;
use super::matching::{Seen, each_seen, match_nodes};
use super::{
    Arena, Budget, Carrier, Finding, Guard, Node, SIDE, SlotMut, TRANSFORMING, ast, included_side, is_copy,
    install, owned, registry_walk, spelled, with_side,
};
use crate::ast::preorder::{self, View, WalkMut};
use std::collections::{BTreeSet, HashSet};
use std::hash::RandomState;

/// What one node carries in the side tables, kept across a document transform.
#[derive(Debug, Clone)]
struct Carried {
    carrier: Option<Carrier>,
    mark: Option<usize>,
    /// Whether it is the root of a snippet copy. Its nodes name their file themselves ([`super::name_copies`]).
    copy: bool,
}

impl Carried {
    const fn any(&self) -> bool {
        self.carrier.is_some() || self.mark.is_some() || self.copy
    }

    /// Enters what the node at `addr` carries.
    fn give(&self, side: &mut super::Side, addr: usize) {
        if let Some(c) = &self.carrier {
            side.carriers.insert(addr, c.clone());
        }
        if let Some(m) = self.mark {
            side.marks.insert(addr, m);
        }
        if self.copy {
            side.copies.insert(addr);
        }
    }
}

/// The side tables of an expanded view by the content of its nodes, to find again in the
/// view a document transform returns: its nodes have new addresses there (C2-H-215, C2-N-092).
#[derive(Debug, Default, Clone)]
pub(crate) struct Kept {
    /// Each carrying node with what it carries and each node equal to one, in document order.
    nodes: Vec<(Seen, Carried)>,
    /// What the fingerprints and places are hashed with.
    state: RandomState,
    budget: Option<Budget>,
    /// The files that the nodes of the copies name.
    named: Named,
}

impl Kept {
    /// Gives `view`, which a transform returned, the names of files back that the transform took from it.
    pub(crate) fn mend(&self, view: &mut owned::Document) {
        self.named.mend(view);
    }

    /// Whether the view holds a snippet copy.
    pub(super) fn holds_copies(&self) -> bool {
        self.nodes.iter().any(|(_, c)| c.copy)
    }
}

/// The side tables of the running render, keyed by the content of each node.
pub(crate) fn keep(nodes: &[Node<'_>], named: Named) -> Kept {
    with_side(|side| {
        let Some(side) = side else {
            return Kept::default();
        };
        let state = RandomState::new();
        let mut kept = Vec::new();
        each_seen(nodes, &state, &mut |n, seen| {
            let at = n.payload_addr();
            let carried = Carried {
                carrier: side.carriers.get(&at).cloned(),
                mark: side.marks.get(&at).copied(),
                copy: side.scope.contains_key(&at) || side.copies.contains(&at),
            };
            kept.push((seen, carried));
        });
        Seen::with_equal(&mut kept, Carried::any);
        Kept {
            nodes: kept,
            state,
            budget: side.budget,
            named,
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
    let mut addrs = Vec::new();
    let mut found = Vec::new();
    each_seen(nodes, &kept.state, &mut |n, seen| {
        addrs.push(n.payload_addr());
        found.push(seen);
    });
    let targets = match_nodes(&kept.nodes, &found);
    for (entry, targets) in std::mem::take(&mut kept.nodes).into_iter().zip(targets) {
        for addr in targets.iter().filter_map(|at| addrs.get(*at)) {
            entry.1.give(&mut side, *addr);
        }
        if targets.is_empty() {
            kept.nodes.push(entry);
        }
    }
    install(Some(side))
}

/// The side tables of the rendered view of `node`, for the copies of its nodes a renderer returns.
pub(crate) fn keep_rendered(node: &Node<'_>) -> Kept {
    keep(std::slice::from_ref(node), Named::default())
}

/// Runs the document transforms of a view with its side tables in reach of [`copy_places`].
pub(crate) fn transforming<T>(kept: &mut Kept, run: impl FnOnce() -> T) -> T {
    let outer = TRANSFORMING.replace(std::mem::take(kept));
    let out = run();
    *kept = TRANSFORMING.replace(outer);
    out
}

/// Keeps the files with the numbers `named`, which a running document transform wrote into `view`.
pub(crate) fn keep_files(view: &owned::Document, named: BTreeSet<usize>) {
    TRANSFORMING.with_borrow_mut(|kept| kept.named.keep(view, named));
}

/// Whether the view the running document transforms read holds a snippet copy.
pub(crate) fn has_copies() -> bool {
    TRANSFORMING.with_borrow(Kept::holds_copies)
}

/// The places of the snippet copies in a pre-order walk without fallbacks over a view the document transforms read.
pub(crate) fn copy_places(view: &owned::Document) -> HashSet<usize> {
    let kept = TRANSFORMING.with_borrow(Clone::clone);
    let arena = Arena::new();
    let doc = view.in_arena_deep(&arena);
    let _guard = restore(doc.children, kept);
    let (mut places, mut next) = (HashSet::new(), 0);
    preorder::visit(doc.children, View::Shown, |n| {
        if is_copy(n) {
            places.insert(next);
        }
        next += 1;
        true
    });
    places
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
pub(crate) fn definition_marks(nodes: &[Node<'_>]) -> HashSet<String> {
    let mut out = HashSet::new();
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
    authored: &HashSet<String>,
) -> Vec<Finding> {
    let mut found = Vec::new();
    let mut walk = WalkMut::new(doc.children, true);
    while let Some((n, top)) = walk.next() {
        match n {
            Node::SnippetUse(u) => {
                let out = spelled(arena, u.name, u.mode == ast::SnippetUseMode::Block, u.pos);
                found.push(unexpanded(&out));
                *n = out;
            }
            Node::SnippetDefinition(d) => {
                if !top || !authored.contains(&definition_key(d)) {
                    found.push(unexpanded(n));
                }
            }
            Node::Include(i) => {
                walk.lists(&true, |f| f(i.children.as_deref_mut().unwrap_or_default()));
            }
            _ => walk.lists(&false, |f| {
                n.for_each_slot_mut(&mut |slot| match slot {
                    SlotMut::List(l) => f(l),
                    SlotMut::One(c) => f(std::slice::from_mut(c)),
                    SlotMut::Json(..) => {}
                });
            }),
        }
    }
    found
}

fn unexpanded(n: &Node<'_>) -> Finding {
    Finding {
        code: "snippet-unexpanded-transform",
        name: String::new(),
        pos: None,
        file: None,
        addr: n.payload_addr(),
        limit: None,
    }
}
