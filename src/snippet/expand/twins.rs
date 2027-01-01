//! Finds the includes of a view again in the view a claim or a document transform made of it. A claim leaves the include
//! in the fallback and puts a copy of it in a slot, so one include can stand there twice.

use super::{AddrMap, Node, SIDE};
use crate::ast::Include;
use std::collections::HashMap;
use std::hash::{BuildHasher, RandomState};

/// The file, path and position of an include with those of the includes around it, hashed, and its number among the
/// equal ones without a position.
pub(super) type Key = (u64, usize);

/// The includes of a view with their keys: the children and slots of an extension, then its fallback.
pub(super) struct Includes<'s> {
    state: &'s RandomState,
    pub(super) found: Vec<(Key, usize)>,
    numbers: Numbers,
}

impl<'s> Includes<'s> {
    pub(super) fn of(nodes: &[Node<'_>], state: &'s RandomState) -> Self {
        let mut includes = Self {
            state,
            found: Vec::new(),
            numbers: Numbers::default(),
        };
        includes.walk(nodes, 0);
        includes
    }

    /// The include of each key, and the first one for each further one with the same key.
    pub(super) fn twins(&self) -> (HashMap<Key, usize>, AddrMap<usize, usize>) {
        let mut first = HashMap::new();
        let mut twins = AddrMap::default();
        for (key, addr) in &self.found {
            let own = *first.entry(*key).or_insert(*addr);
            if own != *addr {
                twins.insert(*addr, own);
            }
        }
        (first, twins)
    }

    fn walk(&mut self, nodes: &[Node<'_>], around: u64) {
        for n in nodes {
            self.node(n, around);
        }
    }

    fn node(&mut self, n: &Node<'_>, around: u64) {
        let (children, slots, fallback) = match n {
            Node::Include(include) => {
                let inside = self.include(include, n.payload_addr(), around);
                self.walk(include.children.as_deref().unwrap_or_default(), inside);
                return;
            }
            Node::BlockExtension(x) => (&*x.children, x.slots.as_deref(), &*x.fallback),
            Node::InlineExtension(x) => (
                &*x.children,
                x.slots.as_deref(),
                x.fallback.as_deref().unwrap_or_default(),
            ),
            _ => {
                crate::resolve::order::all_slots(n).for_each(|c| self.node(c, around));
                return;
            }
        };
        let start = self.numbers.order.len();
        self.walk(children, around);
        for slot in slots.into_iter().flatten() {
            self.walk(slot.nodes, around);
        }
        let end = self.numbers.order.len();
        if start == end {
            self.walk(fallback, around);
            return;
        }
        let next = HashMap::new();
        let outer = self.numbers.again.replace(Again { start, end, next });
        self.walk(fallback, around);
        self.numbers.again = outer;
        self.numbers.forget(end);
    }

    fn include(&mut self, include: &Include<'_>, addr: usize, around: u64) -> u64 {
        let place = include.pos.map(|pos| (pos.start(), pos.end()));
        let hash = self.state.hash_one((around, include.file, include.path, place));
        let number = if place.is_some() { 0 } else { self.numbers.take(hash) };
        self.found.push(((hash, number), addr));
        hash
    }
}

/// The numbers of the includes without a position, by the hash that equal ones share.
#[derive(Default)]
struct Numbers {
    last: HashMap<u64, usize>,
    /// The includes outside of finished fallbacks: the hash of each, and by hash the place in this list with the number.
    order: Vec<u64>,
    placed: HashMap<u64, Vec<(usize, usize)>>,
    again: Option<Again>,
}

/// The includes from `start` to `end` in [`Numbers::order`] stand in the children and slots of an extension, and again
/// in the fallback that is walked.
struct Again {
    start: usize,
    end: usize,
    /// The index in [`Numbers::placed`] of the next one of each hash.
    next: HashMap<u64, usize>,
}

impl Numbers {
    /// The number of an include: that of its twin, or the next one.
    fn take(&mut self, hash: u64) -> usize {
        let number = self.twin(hash).unwrap_or_else(|| {
            let last = self.last.entry(hash).or_default();
            *last += 1;
            *last
        });
        let placed = self.placed.entry(hash).or_default();
        placed.push((self.order.len(), number));
        self.order.push(hash);
        number
    }

    fn twin(&mut self, hash: u64) -> Option<usize> {
        let again = self.again.as_mut()?;
        let placed = self.placed.get(&hash)?;
        let first = || placed.partition_point(|(at, _)| *at < again.start);
        let next = again.next.entry(hash).or_insert_with(first);
        let (at, number) = *placed.get(*next)?;
        *next += 1;
        (at < again.end).then_some(number)
    }

    fn forget(&mut self, end: usize) {
        for hash in self.order.drain(end..) {
            if let Some(placed) = self.placed.get_mut(&hash) {
                placed.pop();
            }
        }
    }
}

/// The first include for each further one that a claim made of it.
pub(super) fn twins(nodes: &[Node<'_>]) -> AddrMap<usize, usize> {
    Includes::of(nodes, &RandomState::new()).twins().1
}

/// The include that stands for the one at `addr` in the side tables.
pub(crate) fn first_twin(addr: usize) -> usize {
    SIDE.with_borrow(|side| {
        let twin = side.as_ref().and_then(|side| side.twins.get(&addr));
        twin.copied().unwrap_or(addr)
    })
}
