//! C2-A-173, C2-N-091: the expansion rewrites the lists of the render's tree,
//! but a finding's path points into the authored tree. Each list the expansion
//! built keeps where its items stand there.

use crate::ast::{Node, Pos};
use crate::hash::AddrMap;

/// Where an item of a list the expansion built stands in the authored tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Origin {
    /// The item at this index of the list as it was before the expansion changed it.
    Authored(usize),
    /// The wrapper or spelled text in place of the use at this index, and the use's position.
    Used { index: usize, pos: Option<Pos> },
    /// The child at `k` of the definition at payload address `def` (C2-N-093).
    Copied { def: usize, k: usize },
    /// Item `k` of the children list at address `list` of the include at index `at` of the
    /// list at address `from`, which the render flattened into this list (C2-N-075).
    Included {
        from: usize,
        at: usize,
        list: usize,
        k: usize,
    },
}

/// The origins of the items of each list the expansion built, by the list's address.
#[derive(Debug, Default)]
pub(crate) struct Kept(AddrMap<usize, Vec<Origin>>);

pub(crate) fn key(list: &[Node<'_>]) -> usize {
    list.as_ptr().addr()
}

impl Kept {
    pub(crate) fn get(&self, list: &[Node<'_>]) -> Option<&[Origin]> {
        if list.is_empty() {
            return None;
        }
        self.at(key(list))
    }

    /// The origins of the list at address `list`.
    pub(crate) fn at(&self, list: usize) -> Option<&[Origin]> {
        if self.0.is_empty() {
            return None;
        }
        self.0.get(&list).map(Vec::as_slice)
    }

    pub(crate) fn take(&mut self, list: &[Node<'_>]) -> Option<Vec<Origin>> {
        if self.0.is_empty() || list.is_empty() {
            return None;
        }
        self.0.remove(&key(list))
    }

    /// An empty list has no address of its own and nothing to place.
    pub(crate) fn set(&mut self, list: &[Node<'_>], origins: Vec<Origin>) {
        if !list.is_empty() {
            self.0.insert(key(list), origins);
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}
