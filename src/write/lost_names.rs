//! C2-W-117: beside another loss a mention or a tag can read back as text, or with the letters behind it, without a report.
//! The names of a tree are compared with those of its source by the letters of the source in front of them.

use super::node::{for_each_slot, is_pointer, name_field, s};
use crate::view::V;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Bound;

/// How many letters beside a name tell it from an equal one, the surest first.
const SIDES: [(usize, usize); 6] = [(64, 64), (8, 8), (8, 0), (0, 8), (2, 0), (0, 0)];

/// A mention or a tag.
pub(super) struct Name<'t> {
    /// The field that holds its value, which tells a mention from a tag.
    field: &'static str,
    value: &'t str,
    /// Where it is in the tree. Empty for a name of a read source.
    path: String,
    /// How many steps its path has.
    depth: usize,
    /// How many letters of the source stand in front of it.
    place: usize,
    /// Where it starts in the text that it was read from, or in the letters of its tree. Nothing where that is not known.
    pub(super) start: Option<usize>,
    /// A number that its sign has in the tree and in the source, where that is known.
    spot: Option<usize>,
    /// Where it starts and ends in the letters that the tree shows.
    shown: (usize, usize),
}

/// What a name with the field `field` starts with.
pub(super) fn sign_of(field: &str) -> char {
    if field == "name" { '#' } else { '@' }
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
    Shared(usize),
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
    /// The reported ones that the source holds at their place.
    pub(super) wrong: HashSet<String>,
}

impl LostNames {
    /// Leaves out those whose report at the node itself stays.
    pub(super) fn leave_out_reported(&mut self, reported: &HashSet<&str>) {
        let Self {
            paths,
            longer,
            wrong,
        } = self;
        let is_open = |path: &String| {
            !reported.contains(path.as_str()) || longer.contains(path) || wrong.contains(path)
        };
        paths.retain(is_open);
    }
}

/// Whether a node that is compared with the source stands in the content of `node`. Most trees need no more than this.
pub(super) fn holds_compared(node: V<'_>) -> bool {
    let mut is_found = false;
    for_each_slot(node, true, &mut |nodes, _, _| {
        is_found = is_found
            || (nodes.iter())
                .any(|node| is_pointer(node) || name_field(node).is_some() || holds_compared(node));
    });
    is_found
}

fn in_front<'p>(name: &Name<'_>) -> Spot<'p> {
    Spot::InFront(name.place)
}

impl Name<'_> {
    /// Where it starts in the `source` that it was read from, if that spells it as it is.
    pub(super) fn start_in(&self, source: &str) -> Option<usize> {
        let start = self.start?;
        let name = source.get(start..)?.strip_prefix(sign_of(self.field))?;
        name.starts_with(self.value).then_some(start)
    }

    /// The name with its place and with how deep it stands, which differs outside a lost node around it.
    fn standing(&self) -> (&str, &str, usize, usize) {
        (self.field, self.value, self.place, self.depth)
    }
}

impl<'t> Names<'t> {
    /// Adds `node` if it is a mention or a tag. `at` is its path with the number of its steps, and `shown` tells where it
    /// stands in the letters that the tree shows. `start` is the one of the [`Name`].
    pub(super) fn add(
        &mut self,
        node: V<'t>,
        at: (&str, usize),
        shown: (usize, usize),
        start: Option<usize>,
    ) {
        let Some(field) = name_field(node) else {
            return;
        };
        self.list.push(Name {
            field,
            value: s(node, field).unwrap_or_default(),
            path: at.0.to_string(),
            depth: at.1,
            place: self.letters,
            start,
            spot: None,
            shown,
        });
    }

    /// Where those with a known start do.
    pub(super) fn starts(&self) -> impl Iterator<Item = usize> {
        self.list.iter().filter_map(|name| name.start)
    }

    /// Sets the spot of each one.
    pub(super) fn set_spots(&mut self, spot_of: impl Fn(&Name<'_>) -> Option<usize>) {
        for name in &mut self.list {
            name.spot = spot_of(name);
        }
    }

    /// Takes out those with a spot that `is_other` gives.
    pub(super) fn leave_out_others(&mut self, is_other: impl Fn(usize) -> bool) {
        self.list.retain(|name| !name.spot.is_some_and(&is_other));
    }

    pub(super) fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// The sign and the value of each one.
    pub(super) fn spelled(&self) -> impl Iterator<Item = (char, &'t str)> {
        self.list
            .iter()
            .map(|name| (sign_of(name.field), name.value))
    }

    /// Whether `source` holds each of them at its place.
    pub(super) fn stand_in(&self, source: &Names<'_>) -> bool {
        let is_at_place = |(name, read): (&Name<'_>, &Name<'_>)| {
            let is_same = name.field == read.field && name.value == read.value;
            is_same && name.place == read.place
        };
        self.is_empty()
            || self.letters == source.letters
                && self.list.len() == source.list.len()
                && self.list.iter().zip(&source.list).all(is_at_place)
    }

    /// The paths of those in `reported` that `source` holds at their place. Unequal letters say nothing about a place.
    pub(super) fn wrong_in(&self, source: &Names<'_>, reported: &HashSet<&str>) -> HashSet<String> {
        if self.letters != source.letters {
            return HashSet::new();
        }
        let there: HashSet<_> = source.list.iter().map(Name::standing).collect();
        let reported = (self.list.iter()).filter(|name| reported.contains(name.path.as_str()));
        let wrong = reported.filter(|name| there.contains(&name.standing()));
        wrong.map(|name| name.path.clone()).collect()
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
        open.pair_shared();
        open.pair(in_front, in_front);
        open.lengthen(in_front, in_front);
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
            wrong: HashSet::new(),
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
    /// Takes out each name with a known spot that the source holds there, as it is or with more behind it.
    fn pair_shared(&mut self) {
        let is_known = |name: &&Name<'_>| name.spot.is_some();
        let (tree, unknown): (Vec<_>, Vec<_>) = self.tree.drain(..).partition(is_known);
        let (source, unknown_source): (Vec<_>, Vec<_>) = self.source.drain(..).partition(is_known);
        (self.tree, self.source) = (tree, source);
        let shared = |name: &Name<'_>| Spot::Shared(name.spot.unwrap_or_default());
        self.pair(shared, shared);
        self.lengthen(shared, shared);
        self.tree.extend(unknown);
        self.source.extend(unknown_source);
    }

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
            let key = (name.field, name.value, in_source(name));
            *there.entry(key).or_default() += 1;
        }
        let mut taken: HashMap<_, usize> = HashMap::new();
        self.tree.retain(|name| {
            let key = (name.field, name.value, in_tree(name));
            let is_there = take(&mut there, &key);
            if is_there {
                *taken.entry(key).or_default() += 1;
            }
            !is_there
        });
        self.source
            .retain(|name| !take(&mut taken, &(name.field, name.value, in_source(name))));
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
            let at = names.entry((name.field, in_source(name))).or_default();
            at.entry(name.value).or_default().push(index);
        }
        let mut taken = HashSet::new();
        self.tree.retain(|name| {
            let Some(there) = names.get_mut(&(name.field, in_tree(name))) else {
                return true;
            };
            // Those that start with the name are the next ones behind it.
            let behind = (Bound::Excluded(name.value), Bound::Unbounded);
            let mut next = there.range_mut::<str, _>(behind);
            let longer = next
                .next()
                .filter(|(longer, _)| longer.starts_with(name.value));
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
