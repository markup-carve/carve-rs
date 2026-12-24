//! Side tables carried across document transforms.

use super::fingerprint::Fingerprints;
use super::{
    AddrMap, Arena, Budget, Carrier, Finding, Guard, Node, SIDE, SlotMut, TRANSFORMING, ast, copy_scope,
    included_side, install, owned, registry_walk, spelled, with_side,
};
use std::collections::{HashMap, VecDeque};
use std::hash::{BuildHasher, RandomState};

/// What one node carries in the side tables, kept across a document transform.
#[derive(Debug, Clone)]
struct Carried {
    carrier: Option<Carrier>,
    mark: Option<usize>,
    /// The include of the copy's definition by its place among the includes, 0 for the top.
    scope: Option<usize>,
}

impl Carried {
    /// Enters what the node at `addr` carries; `includes` holds the includes of its view.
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
    /// Each carrying node with what it carries, in document order.
    nodes: Vec<(Seen, Carried)>,
    /// What the fingerprints and places are hashed with.
    state: RandomState,
    budget: Option<Budget>,
}

/// What finds a node again: its place, the fingerprint of its content and its type.
#[derive(Debug, Clone)]
struct Seen {
    place: u64,
    print: u64,
    kind: &'static str,
    /// The fingerprint of its parent with its index there.
    within: u64,
    /// Whether it stands in the fallback of an extension that holds the same content in a slot.
    spare: bool,
}

/// Where a walk stands: [`Seen::place`], [`Seen::within`] and [`Seen::spare`].
#[derive(Clone, Copy, Default)]
struct At {
    place: u64,
    within: u64,
    spare: bool,
}

/// Makes the place of a node from that of its parent, its parent and its index there.
type Below<'f, 'a> = dyn FnMut(At, Option<&Node<'a>>, usize) -> At + 'f;

/// Visits every node in document order.
fn each_node<'a>(nodes: &[Node<'a>], f: &mut dyn FnMut(&Node<'a>)) {
    each_place(nodes, &mut |at, _, _| at, (At::default(), None), &mut |n, _| f(n));
}

/// Visits every node in document order with its place. `parent` is the place of the
/// parent and the parent, whose slots hold `nodes`.
fn each_place<'a>(
    nodes: &[Node<'a>],
    below: &mut Below<'_, 'a>,
    parent: (At, Option<&Node<'a>>),
    f: &mut dyn FnMut(&Node<'a>, At),
) {
    for (i, n) in nodes.iter().enumerate() {
        let at = below(parent.0, parent.1, i);
        walk_place(n, at, below, f);
    }
}

fn walk_place<'a>(
    n: &Node<'a>,
    at: At,
    below: &mut Below<'_, 'a>,
    f: &mut dyn FnMut(&Node<'a>, At),
) {
    f(n, at);
    if let Node::Include(inc) = n {
        let children = inc.children.as_deref().unwrap_or(&[]);
        each_place(children, below, (at, Some(n)), f);
        return;
    }
    let fallback = spare_fallback(n);
    for (i, c) in crate::resolve::order::all_slots(n).enumerate() {
        let mut inner = below(at, Some(n), i);
        inner.spare = at.spare || fallback.contains(&std::ptr::from_ref(c));
        walk_place(c, inner, below, f);
    }
}

/// The fallback of an extension that has its content in `children` or a slot as well.
fn spare_fallback<'a>(n: &Node<'a>) -> std::ops::Range<*const Node<'a>> {
    let (held, slots, fallback): (_, _, &[Node<'a>]) = match n {
        Node::BlockExtension(x) => (&*x.children, x.slots.as_deref(), &*x.fallback),
        Node::InlineExtension(x) => (
            &*x.children,
            x.slots.as_deref(),
            x.fallback.as_deref().unwrap_or_default(),
        ),
        _ => return [].as_ptr_range(),
    };
    if held.is_empty() && slots.is_none_or(<[_]>::is_empty) {
        return [].as_ptr_range();
    }
    fallback.as_ptr_range()
}

/// Visits every node in document order with what finds it again.
fn each_seen<'a>(nodes: &[Node<'a>], state: &RandomState, f: &mut dyn FnMut(&Node<'a>, Seen)) {
    let prints = Fingerprints::of(nodes, state);
    let below = &mut |at: At, parent: Option<&Node<'a>>, index: usize| At {
        place: state.hash_one((at.place, index)),
        within: state.hash_one((parent.and_then(|n| prints.get(n)), index)),
        spare: at.spare,
    };
    each_place(nodes, below, (At::default(), None), &mut |n, at| {
        let Some(print) = prints.get(n) else { return };
        let seen = Seen {
            place: at.place,
            print,
            kind: n.type_name(),
            within: at.within,
            spare: at.spare,
        };
        f(n, seen);
    });
}

/// The side tables of the running render, keyed by the content of each node.
pub(crate) fn keep(nodes: &[Node<'_>]) -> Kept {
    with_side(|side| {
        let Some(side) = side else {
            return Kept::default();
        };
        let mut includes = HashMap::new();
        each_node(nodes, &mut |n| {
            if matches!(n, Node::Include(_)) {
                let at = includes.len() + 1;
                includes.insert(n.payload_addr(), at);
            }
        });
        let state = RandomState::new();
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
            if carried.carrier.is_some() || carried.mark.is_some() || carried.scope.is_some() {
                kept.push((seen, carried));
            }
        });
        Kept {
            nodes: kept,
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
    let mut includes = Vec::new();
    let mut addrs = Vec::new();
    let mut found = Vec::new();
    each_seen(nodes, &kept.state, &mut |n, seen| {
        if matches!(n, Node::Include(_)) {
            includes.push(n.payload_addr());
        }
        addrs.push(n.payload_addr());
        found.push(seen);
    });
    let targets = match_groups(&kept.nodes, &found);
    for (entry, targets) in std::mem::take(&mut kept.nodes).into_iter().zip(targets) {
        let mut addrs = targets.into_iter().flatten().filter_map(|at| addrs.get(at));
        let Some(first) = addrs.next() else {
            kept.nodes.push(entry);
            continue;
        };
        entry.1.give(&mut side, *first, &includes);
        if let Some(second) = addrs.next() {
            entry.1.give(&mut side, *second, &includes);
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
    TRANSFORMING.with_borrow(|kept| kept.nodes.iter().any(|(_, c)| c.scope.is_some()))
}

/// C2-N-092: the file of each snippet copy in a view the document transforms
/// read, by the place of the copy in a pre-order walk. The includes count from 1.
pub(crate) fn copy_files(view: &owned::Document) -> HashMap<usize, usize> {
    let mut kept = TRANSFORMING.with_borrow(Clone::clone);
    kept.nodes.retain(|(_, carried)| carried.scope.is_some());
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

/// The places of the copies and the numbers of the includes in a pre-order walk.
#[derive(Default)]
struct Places {
    next: usize,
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
                let number = self.includes.len() + 1;
                self.includes.insert(n.payload_addr(), number);
                n.for_each_child(&mut |c| self.walk(c));
            }
            Node::BlockExtension(e) => e.children.iter().for_each(|c| self.walk(c)),
            Node::InlineExtension(e) => e.children.iter().for_each(|c| self.walk(c)),
            _ => n.for_each_child(&mut |c| self.walk(c)),
        }
    }
}

/// Matches the nodes of [`Seen::spare`] apart from the others, since both hold equal
/// nodes. A claim made by a transform adds a second copy in its fallback, which takes the
/// entry of the first; an entry of a fallback without a match may have moved out of it.
fn match_groups<C>(kept: &[(Seen, C)], found: &[Seen]) -> Vec<[Option<usize>; 2]> {
    let mut taken = vec![false; found.len()];
    let mut targets = vec![[None; 2]; kept.len()];
    for (from, to, copy) in [
        (false, false, false),
        (true, true, false),
        (false, true, true),
        (true, false, false),
    ] {
        let open: Vec<bool> = kept
            .iter()
            .zip(&targets)
            .map(|((k, _), [first, _])| k.spare == from && (copy || first.is_none()))
            .collect();
        let group = match_kept(kept, found, &open, to, &mut taken);
        for ([first, second], at) in targets.iter_mut().zip(group) {
            if first.is_none() {
                *first = at;
            } else if copy {
                *second = at;
            }
        }
    }
    targets
}

/// Each `open` kept node takes, in four passes over the nodes no earlier pass took: an equal
/// node at its place; an equal node in an equal parent (a transform moved the parent); an equal
/// node anywhere (a transform moved it); a node of its type at its place (a transform changed
/// it). `spare` picks the group of the found nodes.
fn match_kept<C>(
    kept: &[(Seen, C)],
    found: &[Seen],
    open: &[bool],
    spare: bool,
    taken: &mut [bool],
) -> Vec<Option<usize>> {
    let mut target: Vec<Option<usize>> = vec![None; kept.len()];
    let mut places = AddrMap::default();
    let mut prints: AddrMap<u64, VecDeque<usize>> = AddrMap::default();
    let mut moved: HashMap<(u64, u64), VecDeque<usize>> = HashMap::new();
    let free = found.iter().enumerate().zip(&*taken).filter(|(_, taken)| !**taken);
    for ((at, seen), _) in free.filter(|((_, seen), _)| seen.spare == spare) {
        places.insert(seen.place, at);
        prints.entry(seen.print).or_default().push_back(at);
        let parent = moved.entry((seen.within, seen.print)).or_default();
        parent.push_back(at);
    }
    let at_place = |k: &Seen, same: fn(&Seen, &Seen) -> bool| {
        let at = *places.get(&k.place)?;
        found.get(at).is_some_and(|f| same(k, f)).then_some(at)
    };
    let mut pass = |find: &mut dyn FnMut(&Seen, &[bool]) -> Option<usize>| {
        for (((k, _), open), slot) in kept.iter().zip(open).zip(&mut target) {
            if *open
                && slot.is_none()
                && let Some(at) = find(k, taken)
                && let Some(free) = taken.get_mut(at)
                && !std::mem::replace(free, true)
            {
                *slot = Some(at);
            }
        }
    };
    pass(&mut |k, _| at_place(k, |k, f| k.print == f.print));
    let next = |equal: Option<&mut VecDeque<usize>>, taken: &[bool]| {
        let equal = equal?;
        std::iter::from_fn(|| equal.pop_front()).find(|at| taken.get(*at) == Some(&false))
    };
    pass(&mut |k, taken| next(moved.get_mut(&(k.within, k.print)), taken));
    pass(&mut |k, taken| next(prints.get_mut(&k.print), taken));
    pass(&mut |k, _| at_place(k, |k, f| k.kind == f.kind));
    target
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
