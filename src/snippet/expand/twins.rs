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
    equal: HashMap<u64, usize>,
}

impl<'s> Includes<'s> {
    pub(super) fn of(nodes: &[Node<'_>], state: &'s RandomState) -> Self {
        let mut includes = Self {
            state,
            found: Vec::new(),
            equal: HashMap::new(),
        };
        includes.walk(nodes, 0, false);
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

    fn walk(&mut self, nodes: &[Node<'_>], around: u64, spare: bool) {
        for n in nodes {
            self.node(n, around, spare);
        }
    }

    fn node(&mut self, n: &Node<'_>, around: u64, spare: bool) {
        let (children, slots, fallback) = match n {
            Node::Include(include) => {
                let inside = self.include(include, n.payload_addr(), around, spare);
                self.walk(include.children.as_deref().unwrap_or_default(), inside, spare);
                return;
            }
            Node::BlockExtension(x) => (&*x.children, x.slots.as_deref(), &*x.fallback),
            Node::InlineExtension(x) => (
                &*x.children,
                x.slots.as_deref(),
                x.fallback.as_deref().unwrap_or_default(),
            ),
            _ => {
                crate::resolve::order::all_slots(n).for_each(|c| self.node(c, around, spare));
                return;
            }
        };
        self.walk(children, around, spare);
        for slot in slots.into_iter().flatten() {
            self.walk(slot.nodes, around, spare);
        }
        self.walk(fallback, around, true);
    }

    fn include(&mut self, include: &Include<'_>, addr: usize, around: u64, spare: bool) -> u64 {
        let place = include.pos.map(|pos| (pos.start(), pos.end()));
        let hash = self.state.hash_one((around, include.file, include.path, place));
        let mut number = 0;
        // Without a position the one in a fallback cannot be told from a later include.
        if place.is_none() {
            if spare {
                return hash;
            }
            let equal = self.equal.entry(hash).or_default();
            number = *equal;
            *equal += 1;
        }
        self.found.push(((hash, number), addr));
        hash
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
