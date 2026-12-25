//! The entries that are open at a line start, as the text behind it sees them (C2-I-008,
//! C2-I-118). Two scans that have the same ones there read the rest alike.

/// Where the last `*` and `/` between two word characters stand: how many delimiters of their
/// bracket are open in front, `None` without one.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Words {
    pub(super) star: Option<usize>,
    pub(super) slash: Option<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum BracketSort {
    Plain,
    Image,
    Footnote,
    Ext,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Entry {
    Delimiter {
        mark: char,
        braced: bool,
    },
    /// The words are those in front of it, behind the bracket below.
    Bracket {
        start: usize,
        sort: BracketSort,
        words: Words,
    },
    /// A note that is text. It bounds the delimiters above it until a `]` ends it.
    TextNote { words: Words },
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Node {
    below: Option<usize>,
    entry: Entry,
}

/// The stacks of the scans of one content. The lower entries most often stay from one line start to
/// the next, so they are shared.
#[derive(Default)]
pub(super) struct EntryTree {
    nodes: Vec<Node>,
    /// The stack of the last line start.
    last: Vec<usize>,
    count: usize,
}

impl EntryTree {
    pub(super) fn clear(&mut self) {
        self.nodes.clear();
        self.last.clear();
        self.count = 0;
    }

    pub(super) const fn start_stack(&mut self) {
        self.count = 0;
    }

    /// Opens an entry above the last one of the stack.
    pub(super) fn add(&mut self, entry: Entry) {
        let node = Node {
            below: self.top(),
            entry,
        };
        let known = self.last.get(self.count).copied();
        if known.and_then(|known| self.nodes.get(known)) != Some(&node) {
            self.last.truncate(self.count);
            self.last.push(self.nodes.len());
            self.nodes.push(node);
        }
        self.count += 1;
    }

    pub(super) fn top(&self) -> Option<usize> {
        self.count.checked_sub(1).and_then(|top| self.last.get(top)).copied()
    }

    fn node(&self, number: Option<usize>) -> Option<Node> {
        number.and_then(|number| self.nodes.get(number)).copied()
    }

    /// Whether two stacks are the same down to where `closed` brackets are gone, and in the
    /// delimiters above the next bound then. Where the rest closes a bracket that is not open,
    /// `whole` stacks have to be the same.
    pub(super) fn is_alike(&self, one: Option<usize>, other: Option<usize>, closed: usize, whole: bool) -> bool {
        let (mut one, mut other) = (one, other);
        let mut left = closed;
        while one != other {
            let (upper, known) = (self.node(one), self.node(other));
            if !whole && left == 0 && is_bound(upper) && is_bound(known) {
                return true;
            }
            let (Some(upper), Some(known)) = (upper, known) else {
                return false;
            };
            if upper.entry != known.entry {
                return false;
            }
            if matches!(upper.entry, Entry::Bracket { .. }) {
                left = left.saturating_sub(1);
            }
            one = upper.below;
            other = known.below;
        }
        true
    }
}

const fn is_bound(node: Option<Node>) -> bool {
    !matches!(
        node,
        Some(Node {
            entry: Entry::Delimiter { .. },
            ..
        })
    )
}
