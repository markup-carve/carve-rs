//! Finds the nodes of an expanded view again in the view a claim or a document transform made of it.

use super::fingerprint::Fingerprints;
use super::{AddrMap, Node};
use crate::hash::AddrSet;
use std::collections::{HashMap, VecDeque};
use std::hash::{BuildHasher, RandomState};

/// What finds a node again: its place, the fingerprint of its content and its type.
#[derive(Debug, Clone)]
pub(super) struct Seen {
    at: At,
    print: u64,
    kind: &'static str,
}

impl Seen {
    /// Keeps the nodes that `carries` and those equal to one: each finds itself again, not a node that carries.
    pub(super) fn with_equal<C>(nodes: &mut Vec<(Self, C)>, carries: impl Fn(&C) -> bool) {
        let carrying = nodes.iter().filter(|(_, c)| carries(c));
        let prints: AddrSet<u64> = carrying.map(|(seen, _)| seen.print).collect();
        nodes.retain(|(seen, c)| carries(c) || seen.at.group != Group::Apart && prints.contains(&seen.print));
    }
}

/// Where a node stands in a view.
#[derive(Debug, Clone, Copy, Default)]
struct At {
    /// The hash of the indexes from the root to the node.
    place: u64,
    /// The fingerprint of its parent with its index there.
    within: u64,
    /// The place of its parent.
    around: u64,
    /// The numbers of the node and its parent in document order.
    number: usize,
    parent: Option<usize>,
    group: Group,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Group {
    #[default]
    Main,
    /// In the fallback of the extension with this number, which holds the same content in a slot.
    Spare(usize),
    /// No copy of a use: in the list a table of contents makes of the headings, or in a snippet definition.
    Apart,
}

/// Makes the place of a node from that of its parent, its parent and its index there.
type Below<'f, 'a> = dyn FnMut(At, Option<&Node<'a>>, usize) -> At + 'f;

/// Visits every node in document order.
pub(super) fn each_node<'a>(nodes: &[Node<'a>], f: &mut dyn FnMut(&Node<'a>)) {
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
    let (fallback, list) = (spare_fallback(n), generated_list(n));
    for (i, c) in crate::resolve::order::all_slots(n).enumerate() {
        let mut inner = below(at, Some(n), i);
        inner.group = if at.group != Group::Main {
            at.group
        } else if fallback.contains(&std::ptr::from_ref(c)) {
            Group::Spare(at.number)
        } else if list.contains(&std::ptr::from_ref(c)) || matches!(n, Node::SnippetDefinition(_)) {
            Group::Apart
        } else {
            Group::Main
        };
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

/// The entries of a table of contents, which hold copies of the headings.
fn generated_list<'a>(n: &Node<'a>) -> std::ops::Range<*const Node<'a>> {
    let Node::BlockExtension(x) = n else {
        return [].as_ptr_range();
    };
    if !matches!(x.name, "carve.toc" | "carve.tocPlacement") {
        return [].as_ptr_range();
    }
    let mut slots = x.slots.as_deref().unwrap_or_default().iter();
    slots
        .find(|slot| slot.name == "list")
        .map_or([].as_ptr_range(), |slot| slot.nodes.as_ptr_range())
}

/// Visits every node in document order with what finds it again.
pub(super) fn each_seen<'a>(
    nodes: &[Node<'a>],
    state: &RandomState,
    f: &mut dyn FnMut(&Node<'a>, Seen),
) {
    let prints = Fingerprints::of(nodes, state);
    let mut count = 0;
    let below = &mut |at: At, parent: Option<&Node<'a>>, index: usize| {
        let number = count;
        count += 1;
        At {
            place: state.hash_one((at.place, index)),
            within: state.hash_one((parent.and_then(|n| prints.get(n)), index)),
            around: at.place,
            number,
            parent: parent.is_some().then_some(at.number),
            group: at.group,
        }
    };
    each_place(nodes, below, (At::default(), None), &mut |n, at| {
        // A node without a fingerprint equals no other.
        let print = prints.get(n).unwrap_or_else(|| state.hash_one((at.number, at.place)));
        let kind = n.type_name();
        f(n, Seen { at, print, kind });
    });
}

/// The numbers in `found` of the nodes each kept node is found as, none where it is gone.
///
/// The nodes of a [`Group::Spare`] are matched apart from the others, since both hold equal
/// nodes. A claim adds a second copy in its fallback, which takes the entry of the first; an
/// entry of a fallback without a match may have moved out of it.
pub(super) fn match_nodes<C>(kept: &[(Seen, C)], found: &[Seen]) -> Vec<Vec<usize>> {
    let mut taken = vec![false; found.len()];
    let mut targets = vec![Vec::new(); kept.len()];
    let run = |from: bool, to: bool, targets: &mut [Vec<usize>], taken: &mut [bool]| {
        let open: Vec<bool> = kept
            .iter()
            .zip(&*targets)
            .map(|((k, _), found)| spare(k) == from && found.is_empty())
            .collect();
        let group = match_group(kept, found, &open, to, taken);
        for (target, at) in targets.iter_mut().zip(group) {
            target.extend(at);
        }
    };
    run(false, false, &mut targets, &mut taken);
    run(true, true, &mut targets, &mut taken);
    mirrors(found, &mut targets, &mut taken);
    run(false, true, &mut targets, &mut taken);
    run(true, false, &mut targets, &mut taken);
    targets
}

const fn spare(seen: &Seen) -> bool {
    matches!(seen.at.group, Group::Spare(_))
}

/// Gives each target in a slot the equal node in the fallback of every extension around it.
fn mirrors(found: &[Seen], targets: &mut [Vec<usize>], taken: &mut [bool]) {
    let mut fallbacks: HashMap<(usize, u64), VecDeque<usize>> = HashMap::new();
    for (number, seen) in found.iter().enumerate() {
        if let Group::Spare(extension) = seen.at.group {
            let equal = fallbacks.entry((extension, seen.print)).or_default();
            equal.push_back(number);
        }
    }
    for target in targets {
        let Some(main) = target.first().and_then(|at| found.get(*at)) else {
            continue;
        };
        if spare(main) {
            continue;
        }
        let mut around = main.at.parent;
        while let Some(extension) = around {
            let at = next_free(fallbacks.get_mut(&(extension, main.print)), taken);
            if let Some(free) = at.and_then(|at| taken.get_mut(at)) {
                *free = true;
                target.extend(at);
            }
            around = found.get(extension).and_then(|seen| seen.at.parent);
        }
    }
}

/// The first of the equal nodes that no kept node took.
fn next_free(equal: Option<&mut VecDeque<usize>>, taken: &[bool]) -> Option<usize> {
    let equal = equal?;
    std::iter::from_fn(|| equal.pop_front()).find(|at| taken.get(*at) == Some(&false))
}

/// Each `open` kept node takes, in six passes over the nodes no earlier pass took: an equal
/// node at its place in an equal parent; an equal node in an equal parent (a transform moved the
/// parent); the next equal node of its parent where none came or went (a transform moved it there);
/// an equal node at its place; an equal node anywhere (a transform moved it); a node of its type at
/// its place (a transform changed it). `to` picks the found nodes: those of a [`Group::Spare`] or of [`Group::Main`].
fn match_group<C>(
    kept: &[(Seen, C)],
    found: &[Seen],
    open: &[bool],
    to: bool,
    taken: &mut [bool],
) -> Vec<Option<usize>> {
    let mut target: Vec<Option<usize>> = vec![None; kept.len()];
    let mut places = AddrMap::default();
    let mut prints: AddrMap<u64, VecDeque<usize>> = AddrMap::default();
    let mut moved: HashMap<(u64, u64), VecDeque<usize>> = HashMap::new();
    let mut beside: HashMap<(u64, u64), VecDeque<usize>> = HashMap::new();
    let free = found.iter().enumerate().zip(&*taken).filter(|(_, taken)| !**taken);
    for ((at, seen), _) in free {
        if seen.at.group == Group::Apart || spare(seen) != to {
            continue;
        }
        places.insert(seen.at.place, at);
        prints.entry(seen.print).or_default().push_back(at);
        let parent = moved.entry((seen.at.within, seen.print)).or_default();
        parent.push_back(at);
        beside.entry((seen.at.around, seen.print)).or_default().push_back(at);
    }
    let mut counts: HashMap<_, usize> = HashMap::new();
    for ((k, _), _) in kept.iter().zip(open).filter(|(_, open)| **open) {
        *counts.entry((k.at.around, k.print)).or_default() += 1;
    }
    beside.retain(|key, equal| counts.get(key) == Some(&equal.len()));
    let at_place = |k: &Seen, same: fn(&Seen, &Seen) -> bool| {
        let at = *places.get(&k.at.place)?;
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
    pass(&mut |k, _| at_place(k, |k, f| k.print == f.print && k.at.within == f.at.within));
    pass(&mut |k, taken| next_free(moved.get_mut(&(k.at.within, k.print)), taken));
    pass(&mut |k, taken| next_free(beside.get_mut(&(k.at.around, k.print)), taken));
    pass(&mut |k, _| at_place(k, |k, f| k.print == f.print));
    pass(&mut |k, taken| next_free(prints.get_mut(&k.print), taken));
    pass(&mut |k, _| at_place(k, |k, f| k.kind == f.kind));
    target
}
