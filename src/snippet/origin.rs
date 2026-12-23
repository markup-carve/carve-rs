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
    /// The wrapper or spelled text in place of the use at this index.
    Used { index: usize, site: UseSite },
    /// The child at `k` of the definition at payload address `def` (C2-N-093); with `core`, of
    /// the definition in its core form, as a copy in a fallback has it (C2-X-022).
    Copied { def: usize, k: usize, core: bool },
    /// Item `k` of the children list at address `list` of the include at index `at` of the
    /// list at address `from`, which the render flattened into this list (C2-N-075).
    Included {
        from: usize,
        at: usize,
        list: usize,
        k: usize,
    },
}

/// Where a use stood: its position and the file that holds it, an index into [`Kept`]'s files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct UseSite {
    pub pos: Option<Pos>,
    pub file: Option<usize>,
}

/// The origins of the items of each list the expansion built, by the list's address.
#[derive(Debug, Default)]
pub(crate) struct Kept {
    lists: AddrMap<usize, ListOrigins>,
    files: Vec<String>,
}

#[derive(Debug)]
pub(crate) enum ListOrigins {
    Items(Vec<Origin>),
    Copy { def: usize, len: usize, core: bool },
}

impl ListOrigins {
    pub(crate) fn get(&self, index: usize) -> Option<Origin> {
        match self {
            Self::Items(items) => items.get(index).copied(),
            Self::Copy { def, len, core } => (index < *len).then_some(Origin::Copied {
                def: *def,
                k: index,
                core: *core,
            }),
        }
    }

    pub(crate) fn len(&self) -> usize {
        match self {
            Self::Items(items) => items.len(),
            Self::Copy { len, .. } => *len,
        }
    }

    pub(crate) fn into_vec(self) -> Vec<Origin> {
        match self {
            Self::Items(items) => items,
            Self::Copy { def, len, core } => (0..len)
                .map(|k| Origin::Copied { def, k, core })
                .collect(),
        }
    }
}

pub(crate) fn key(list: &[Node<'_>]) -> usize {
    list.as_ptr().addr()
}

impl Kept {
    pub(crate) fn get(&self, list: &[Node<'_>]) -> Option<&ListOrigins> {
        if list.is_empty() {
            return None;
        }
        self.at(key(list))
    }

    /// The origins of the list at address `list`.
    pub(crate) fn at(&self, list: usize) -> Option<&ListOrigins> {
        if self.lists.is_empty() {
            return None;
        }
        self.lists.get(&list)
    }

    pub(crate) fn take(&mut self, list: &[Node<'_>]) -> Option<Vec<Origin>> {
        if self.lists.is_empty() || list.is_empty() {
            return None;
        }
        self.lists.remove(&key(list)).map(ListOrigins::into_vec)
    }

    /// An empty list has no address of its own and nothing to place.
    pub(crate) fn set(&mut self, list: &[Node<'_>], origins: Vec<Origin>) {
        if !list.is_empty() {
            self.lists.insert(key(list), ListOrigins::Items(origins));
        }
    }

    pub(crate) fn set_copy(&mut self, list: &[Node<'_>], def: usize, core: bool) {
        if !list.is_empty() {
            self.lists.insert(key(list), ListOrigins::Copy { def, len: list.len(), core });
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.lists.is_empty()
    }

    /// The index of the file `name` in this table, added on first use.
    pub(crate) fn file_index(&mut self, name: &str) -> usize {
        if let Some(at) = self.files.iter().position(|file| file == name) {
            return at;
        }
        self.files.push(name.to_string());
        self.files.len() - 1
    }

    pub(crate) fn file(&self, index: usize) -> Option<&str> {
        self.files.get(index).map(String::as_str)
    }
}
