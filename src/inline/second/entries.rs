//! The entries that are open at a line start, as the text behind it sees them (C2-I-008, C2-I-118).
//! Two passes that have the same ones there read the rest alike.
use crate::hash::AddrMap;

/// What an entry is to the text behind it.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(in crate::inline) enum Role {
    Delimiter { mark: char, braced: bool },
    /// A bracket, with the offset of its opener.
    Plain(usize),
    Image(usize),
    Footnote(usize),
    Extension(usize),
    /// A note that is text and still bounds what follows.
    TextNote,
}

impl Role {
    const fn is_delimiter(self) -> bool {
        matches!(self, Self::Delimiter { .. })
    }

    const fn is_bracket(self) -> bool {
        !matches!(self, Self::Delimiter { .. } | Self::TextNote)
    }
}

/// How many of the delimiters of a level stand in front of the last `*` and the last `/` between two
/// word characters, where there is one. That decides which of them a closer takes along (C2-I-053).
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
pub(in crate::inline) struct Words {
    pub(in crate::inline) star: Option<usize>,
    pub(in crate::inline) slash: Option<usize>,
}

/// An open entry. Equal ones are alike to what follows.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(in crate::inline) struct Entry {
    pub(in crate::inline) role: Role,
    /// Those that a bracket keeps of the level around it.
    pub(in crate::inline) words: Words,
}

/// The number of an entry with all those below it.
type Id = usize;

struct Node {
    below: Option<Id>,
    entry: Entry,
}

/// Every stack of entries that a content had at a line start. Equal stacks have equal numbers.
#[derive(Default)]
pub(in crate::inline) struct EntryTable {
    nodes: Vec<Node>,
    ids: AddrMap<(Option<Id>, Entry), Id>,
    /// The stack of the last line start. The lower entries most often stay for the next one.
    last: Vec<Id>,
    /// How many entries of the next one are known to be the same.
    same: usize,
    is_same: bool,
}

impl EntryTable {
    /// A line starts; `add` takes its entries from the lowest one on.
    pub(in crate::inline) const fn start(&mut self) {
        self.same = 0;
        self.is_same = true;
    }

    pub(in crate::inline) fn add(&mut self, entry: Entry) {
        if self.is_same {
            let known = self.last.get(self.same).and_then(|&id| self.nodes.get(id));
            if known.is_some_and(|node| node.entry == entry) {
                self.same += 1;
                return;
            }
            self.is_same = false;
            self.last.truncate(self.same);
        }
        let below = self.last.last().copied();
        let nodes = &mut self.nodes;
        let id = *self.ids.entry((below, entry)).or_insert_with(|| {
            nodes.push(Node { below, entry });
            nodes.len() - 1
        });
        self.last.push(id);
    }

    /// The number of the stack that was added.
    pub(in crate::inline) fn finish(&mut self) -> Option<Id> {
        if self.is_same {
            self.last.truncate(self.same);
        }
        self.last.last().copied()
    }

    /// Whether two stacks are the same down to where `closed` brackets are gone, and in the delimiters
    /// that are open above the next bracket then. Where the rest closes a bracket that is not open,
    /// `whole` stacks have to be the same.
    pub(super) fn is_same(&self, mut one: Option<Id>, mut other: Option<Id>, closed: usize, whole: bool) -> bool {
        let mut left = closed;
        while one != other {
            let (a, b) = (self.node(one), self.node(other));
            let ends = |node: Option<&Node>| node.is_none_or(|node| !node.entry.role.is_delimiter());
            if !whole && left == 0 && ends(a) && ends(b) {
                return true;
            }
            let (Some(a), Some(b)) = (a, b) else {
                return false;
            };
            if a.entry != b.entry {
                return false;
            }
            if a.entry.role.is_bracket() {
                left = left.saturating_sub(1);
            }
            one = a.below;
            other = b.below;
        }
        true
    }

    fn node(&self, id: Option<Id>) -> Option<&Node> {
        id.and_then(|id| self.nodes.get(id))
    }
}
