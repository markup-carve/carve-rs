//! C2-W-117: beside another loss a mention or a tag can read back as text, or with the letters behind it, without a report.
//! The names of a tree are compared with those of its source by the letters of the source in front of them.

use super::node::{kind, name_field, s};
use crate::ast::NodeKind;
use crate::view::V;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Bound;

/// How many letters beside a name tell it from an equal one, the surest first.
const SIDES: [(usize, usize); 6] = [(64, 64), (8, 8), (8, 0), (0, 8), (2, 0), (0, 0)];

/// A mention or a tag.
pub(super) struct Name<'t> {
    kind: NodeKind,
    name: &'t str,
    path: String,
    /// How many letters of the source stand in front of it.
    place: usize,
    /// Where it starts and ends in the letters that the tree shows.
    shown: (usize, usize),
}

/// The names of a tree in document order, and the letters that its source holds.
#[derive(Default)]
pub(super) struct Names<'t> {
    list: Vec<Name<'t>>,
    pub(super) letters: usize,
}

/// What tells where a name stands.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Spot<'p> {
    InFront(usize),
    /// Where the parse drops letters, as the number of a list, only the count of those behind it is the same.
    Behind(usize),
    Beside(&'p str, &'p str),
}

/// The names of one side, with the letters that it shows.
struct Side<'p, 't> {
    names: &'p Names<'t>,
    shown: &'p str,
}

impl<'p> Side<'p, '_> {
    fn in_front(&self, name: &Name<'_>) -> Spot<'p> {
        Spot::InFront(name.place)
    }

    fn behind(&self, name: &Name<'_>) -> Spot<'p> {
        Spot::Behind(self.names.letters.saturating_sub(name.place))
    }

    fn beside(&self, name: &Name<'_>, (before, behind): (usize, usize)) -> Spot<'p> {
        let (start, end) = name.shown;
        let front = self.shown.get(..start).unwrap_or_default();
        let back = self.shown.get(end..).unwrap_or_default();
        Spot::Beside(
            super::kept_links::last_letters(front, before),
            super::kept_links::first_letters(back, behind),
        )
    }
}

/// The names of a tree that its source does not hold.
#[derive(Default)]
pub(super) struct LostNames {
    pub(super) paths: HashSet<String>,
    /// Those of them that the source holds with more behind them.
    pub(super) longer: HashSet<String>,
}

impl<'t> Names<'t> {
    /// Adds `node` if it is a mention or a tag. `shown` tells where it stands in the letters that the tree shows.
    pub(super) fn add(&mut self, node: V<'t>, path: &str, shown: (usize, usize)) {
        let Some(name) = name_field(node).and_then(|field| s(node, field)) else {
            return;
        };
        self.list.push(Name {
            kind: kind(node),
            name,
            path: path.to_string(),
            place: self.letters,
            shown,
        });
    }

    pub(super) fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// Whether `source` holds each of them at its place.
    pub(super) fn stand_in(&self, source: &Names<'_>) -> bool {
        let is_at_place = |(name, read): (&Name<'_>, &Name<'_>)| {
            let is_same = name.kind == read.kind && name.name == read.name;
            is_same && name.place == read.place
        };
        self.is_empty()
            || self.letters == source.letters
                && self.list.len() == source.list.len()
                && self.list.iter().zip(&source.list).all(is_at_place)
    }

    /// Those that `source` does not hold. Both come with the letters that they show.
    pub(super) fn lost_in(&self, shown: &str, (source, read): (&Names<'_>, &str)) -> LostNames {
        let tree = Side { names: self, shown };
        let read = Side {
            names: source,
            shown: read,
        };
        let mut open = Open {
            tree: self.list.iter().collect(),
            source: source.list.iter().collect(),
            longer: HashSet::new(),
        };
        open.pair(|name| tree.in_front(name), |name| read.in_front(name));
        open.lengthen(|name| tree.in_front(name), |name| read.in_front(name));
        if self.letters != source.letters {
            open.pair(|name| tree.behind(name), |name| read.behind(name));
            open.lengthen(|name| tree.behind(name), |name| read.behind(name));
            for sides in SIDES {
                open.pair(
                    |name| tree.beside(name, sides),
                    |name| read.beside(name, sides),
                );
            }
        }
        let paths = open.tree.iter().map(|name| name.path.clone());
        let mut lost = LostNames {
            paths: paths.collect(),
            longer: open.longer,
        };
        lost.paths.extend(lost.longer.iter().cloned());
        lost
    }
}

/// The names of both sides that have none on the other one yet.
struct Open<'p, 't, 'r> {
    tree: Vec<&'p Name<'t>>,
    source: Vec<&'p Name<'r>>,
    longer: HashSet<String>,
}

impl<'p> Open<'p, '_, '_> {
    /// Takes out each name that stands at the same spot on both sides.
    fn pair(
        &mut self,
        in_tree: impl Fn(&Name<'_>) -> Spot<'p>,
        in_source: impl Fn(&Name<'_>) -> Spot<'p>,
    ) {
        if self.tree.is_empty() || self.source.is_empty() {
            return;
        }
        let mut there: HashMap<_, usize> = HashMap::new();
        for name in &self.source {
            let key = (name.kind, name.name, in_source(name));
            *there.entry(key).or_default() += 1;
        }
        let mut taken: HashMap<_, usize> = HashMap::new();
        self.tree.retain(|name| {
            let key = (name.kind, name.name, in_tree(name));
            let is_there = take(&mut there, &key);
            if is_there {
                *taken.entry(key).or_default() += 1;
            }
            !is_there
        });
        self.source
            .retain(|name| !take(&mut taken, &(name.kind, name.name, in_source(name))));
    }

    /// Takes out each name of the tree that the source holds with more behind it, with that one.
    fn lengthen(
        &mut self,
        in_tree: impl Fn(&Name<'_>) -> Spot<'p>,
        in_source: impl Fn(&Name<'_>) -> Spot<'p>,
    ) {
        if self.tree.is_empty() || self.source.is_empty() {
            return;
        }
        let mut names: HashMap<_, BTreeMap<&str, Vec<usize>>> = HashMap::new();
        for (index, name) in self.source.iter().enumerate() {
            let at = names.entry((name.kind, in_source(name))).or_default();
            at.entry(name.name).or_default().push(index);
        }
        let mut taken = HashSet::new();
        self.tree.retain(|name| {
            let Some(there) = names.get_mut(&(name.kind, in_tree(name))) else {
                return true;
            };
            // Those that start with the name are the next ones behind it.
            let behind = (Bound::Excluded(name.name), Bound::Unbounded);
            let mut next = there.range_mut::<str, _>(behind);
            let longer = next
                .next()
                .filter(|(longer, _)| longer.starts_with(name.name));
            let index = longer.and_then(|(_, places)| places.pop());
            if let Some(index) = index {
                taken.insert(index);
                self.longer.insert(name.path.clone());
            }
            index.is_none()
        });
        let mut index = 0;
        self.source.retain(|_| {
            index += 1;
            !taken.contains(&(index - 1))
        });
    }
}

/// Counts one of `key` down, if there is one.
fn take<K: std::hash::Hash + Eq>(counts: &mut HashMap<K, usize>, key: &K) -> bool {
    let count = counts.get_mut(key).filter(|count| **count > 0);
    count.map(|count| *count -= 1).is_some()
}
