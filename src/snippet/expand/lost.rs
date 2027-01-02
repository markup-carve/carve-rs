//! Finds the nodes of a view that named a file again in the view that a document transform returned without their names
//! (C2-N-092).

use crate::ast::owned::{Document, Node};
use crate::ast::preorder::{Lists, View, reverse_from};
use crate::resolve::files::{CONTENT, OWN};
use std::cell::OnceCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::{BuildHasher, RandomState};
use std::mem::{Discriminant, discriminant};

/// What a node with a name looks up.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) enum Key {
    Link(String),
    Image(String),
    Abbreviation(String),
    Note(String),
    /// The target of the link around a copied title.
    Title(String),
}

impl Key {
    pub(super) fn of(n: &Node) -> Option<Self> {
        Some(match n {
            Node::Link(x) => match &x.key {
                Some(key) => Self::Link(key.to_string()),
                None => Self::Title(x.href.as_deref().filter(|href| href.starts_with('#'))?.to_string()),
            },
            Node::Image(x) => Self::Image(x.key.as_deref()?.to_string()),
            Node::Abbreviation(x) => Self::Abbreviation(x.key.to_string()),
            Node::FootnoteRef(x) => Self::Note(x.key.to_string()),
            _ => return None,
        })
    }

    /// The field that holds the name.
    pub(super) const fn field(&self) -> &'static str {
        if matches!(self, Self::Title(_)) { CONTENT } else { OWN }
    }
}

/// A node with a [`Key`].
#[derive(Debug, Clone, Copy)]
pub(super) struct Spot {
    pub(super) name: Option<usize>,
    /// How many nodes with a key the walk met before it.
    pub(super) number: usize,
    /// The hash of what the node holds without `data` and positions.
    pub(super) content: u64,
    /// Whether it has a position, as what an author wrote does and a copy does not.
    pub(super) placed: bool,
}

/// What equal nodes share.
type Print = (u64, bool);

impl Spot {
    const fn print(&self) -> Print {
        (self.content, self.placed)
    }

    /// A transform can take a position away, so a node that has one now is not the one without.
    const fn can_become(&self, now: &Self) -> bool {
        self.placed || !now.placed
    }
}

/// The hashes of the indexes from the root to a node, the first of them counted from the start and from the end. Blocks that
/// a transform adds or removes on one side of a node leave one of the two.
type Place = [u64; 2];

/// A walk in the order of [`visit`] with the place of each node.
struct Places<'s, 'n> {
    state: &'s RandomState,
    /// Whether the kinds of the nodes around it count.
    kinds: bool,
    /// The nodes that are left of each list, the place of the list, and how many of its nodes are done.
    open: Vec<(&'n [Node], Place, usize)>,
}

impl<'n> Places<'_, 'n> {
    /// `last` is the number of nodes at the top.
    fn next(&mut self, last: usize) -> Option<(&'n Node, Place)> {
        loop {
            let (nodes, around, index) = self.open.last_mut()?;
            let Some((n, rest)) = nodes.split_first() else {
                self.open.pop();
                continue;
            };
            let at = *index;
            let from_end = if *around == [0; 2] { last - at } else { at };
            let [start, end] = *around;
            let kind = self.kinds.then(|| n.type_name());
            let place = [(start, at), (end, from_end)].map(|own| self.state.hash_one((own, kind)));
            (*nodes, *index) = (rest, at + 1);
            let first = self.open.len();
            let mut list = 0_usize;
            n.lists(View::All, &mut |_, nodes| {
                list += 1;
                self.open.push((nodes, place.map(|own| self.state.hash_one((own, list))), 0));
            });
            reverse_from(&mut self.open, first);
            return Some((n, place));
        }
    }
}

/// Where each node with a key stands, in the order of the walk.
fn places(state: &RandomState, kinds: bool, view: &Document) -> Vec<Place> {
    let last = view.children.len();
    let mut walk = Places { state, kinds, open: vec![(&view.children[..], [0; 2], 0)] };
    let nodes = std::iter::from_fn(|| walk.next(last));
    nodes.filter(|(n, _)| Key::of(n).is_some()).map(|(_, place)| place).collect()
}

/// The places of the nodes before and after a transform, read where a name is gone.
struct Both<'v> {
    state: &'v RandomState,
    views: [&'v Document; 2],
    places: [OnceCell<[Vec<Place>; 2]>; 2],
}

/// Whether the nodes around a node are of the same kinds in the same place.
#[derive(Debug, Clone, Copy)]
enum Around {
    Same,
    Any,
}

impl Both<'_> {
    /// Those of `old` and `now` that stand in the same place.
    fn aligned(&self, around: Around, old: &[Found], now: &[Found], can_be: impl Fn(&Spot, &Spot) -> bool) -> Vec<(Spot, Spot)> {
        let [same, any] = &self.places;
        let (known, kinds) = match around {
            Around::Same => (same, true),
            Around::Any => (any, false),
        };
        let [before, after] = known.get_or_init(|| self.views.map(|view| places(self.state, kinds, view)));
        let pairs = [0, 1].map(|side| {
            let at = |places: &[Place], own: &Spot| places.get(own.number).and_then(|place| place.get(side)).copied();
            let old = old.iter().map(|(kind, own)| ((*kind, at(before, own)), *own));
            let old: HashMap<_, Spot> = old.collect();
            let pairs = now.iter().filter_map(|(kind, own)| Some((*old.get(&(*kind, at(after, own)))?, *own)));
            pairs.filter(|(old, own)| old.can_become(own) && can_be(old, own)).collect::<Vec<_>>()
        });
        let [first, last] = splits(&pairs);
        let [start, end] = pairs;
        let ends: HashMap<_, _> = end.iter().map(|(old, own)| (own.number, old.name)).collect();
        let (start, mut gone) = (start.into_iter().filter(|(_, own)| own.number < last), HashSet::new());
        let start = start.map(|(mut old, own)| {
            // The count from the end fits as well, and an equal node elsewhere can be the one.
            let other = ends.get(&own.number).is_some_and(|name| *name != old.name);
            if own.number >= first && other && old.content == own.content {
                old.name = None;
            }
            (old, own)
        });
        let end = end.into_iter().filter(|(_, own)| own.number >= last);
        start.chain(end).filter(|(old, _)| gone.insert(old.number)).collect()
    }
}

/// A node with what kind of key it has.
type Found = (Discriminant<Key>, Spot);

/// Takes the nodes of `pairs` out of both lists.
fn take_out(pairs: &[(Spot, Spot)], old: &mut Vec<Found>, now: &mut Vec<Found>) {
    let (gone, found): (HashSet<_>, HashSet<_>) = pairs.iter().map(|(old, own)| (old.number, own.number)).unzip();
    old.retain(|(_, own)| !gone.contains(&own.number));
    now.retain(|(_, own)| !found.contains(&own.number));
}

/// The names that a transform took, by the number of the node, and what is left to compare.
pub(super) struct Lost<'v> {
    both: Both<'v>,
    pub(super) names: HashMap<usize, usize>,
    /// The nodes of before that are not found again, also those without a name.
    left: Vec<Found>,
    /// The nodes without a name that equal none of before.
    open: Vec<Found>,
    /// The nodes that kept their name but had another key.
    kept: Vec<Found>,
    met: HashSet<Key>,
}

impl<'v> Lost<'v> {
    pub(super) fn new(state: &'v RandomState, before: &'v Document, after: &'v Document) -> Self {
        Self {
            both: Both {
                state,
                views: [before, after],
                places: [OnceCell::new(), OnceCell::new()],
            },
            names: HashMap::new(),
            left: Vec::new(),
            open: Vec::new(),
            kept: Vec::new(),
            met: HashSet::new(),
        }
    }

    fn give(&mut self, own: &Spot, name: Option<usize>) {
        self.names.extend(name.map(|name| (own.number, name)));
    }

    /// Whether a name is left to give.
    pub(super) fn any_left(&self) -> bool {
        self.left.iter().any(|(_, own)| own.name.is_some())
    }

    /// Nodes of a key that no node has any more.
    pub(super) fn gone(&mut self, key: &Key, before: &[Spot]) {
        if !self.met.contains(key) {
            self.left.extend(before.iter().map(|own| (discriminant(key), *own)));
        }
    }

    /// Gives the nodes `after` a transform that have no name that of an equal node `before` it.
    pub(super) fn find_equal(&mut self, key: &Key, before: &[Spot], after: &[Spot]) {
        self.met.insert(key.clone());
        let in_place = before.len() == after.len()
            && before.iter().zip(after).all(|(old, own)| {
                old.content == own.content && old.can_become(own) && (own.name.is_none() || own.name == old.name)
            });
        if in_place {
            for (old, own) in before.iter().zip(after).filter(|(_, own)| own.name.is_none()) {
                self.give(own, old.name);
            }
            return;
        }
        let kind = discriminant(key);
        let (left, kept) = without_kept(before, after);
        self.kept.extend(kept.into_iter().map(|own| (kind, own)));
        let mut left: Vec<Found> = left.into_iter().map(|own| (kind, own)).collect();
        let open = after.iter().filter(|own| own.name.is_none());
        let mut open: Vec<Found> = open.map(|own| (kind, *own)).collect();
        if left.iter().any(|(_, own)| own.name.is_some()) && !open.is_empty() {
            // A node that stayed is not one of the equal nodes elsewhere. One that still has its position is found by that.
            let prints: HashSet<Print> = open.iter().map(|(_, own)| own.print()).collect();
            let pairs = self.both.aligned(Around::Same, &left, &open, |old, own| {
                old.content == own.content && (old.placed == own.placed || !prints.contains(&old.print()))
            });
            for (old, own) in &pairs {
                self.give(own, old.name);
            }
            take_out(&pairs, &mut left, &mut open);
            self.find_elsewhere(&mut left, &mut open);
        }
        self.find_repeated(before, after, &mut open);
        self.left.extend(left);
        self.open.extend(open);
    }

    /// Gives a node that a transform repeated the name that all equal ones had.
    fn find_repeated(&mut self, before: &[Spot], after: &[Spot], open: &mut Vec<Found>) {
        if open.is_empty() {
            return;
        }
        // Where a transform took positions, an equal node that had one can be the original too.
        let mut placed: HashMap<u64, i64> = HashMap::new();
        for (nodes, step) in [(before, 1), (after, -1)] {
            for own in nodes.iter().filter(|own| own.placed) {
                *placed.entry(own.content).or_default() += step;
            }
        }
        let mut names: HashMap<Print, Option<usize>> = HashMap::new();
        for own in before {
            let lost = own.placed && placed.get(&own.content).is_some_and(|count| *count > 0);
            for print in std::iter::once(own.print()).chain(lost.then_some((own.content, false))) {
                let name = names.entry(print).or_insert(own.name);
                *name = name.filter(|name| own.name == Some(*name));
            }
        }
        open.retain(|(_, own)| {
            let name = names.get(&own.print()).copied().flatten();
            self.give(own, name);
            name.is_none()
        });
    }

    /// Gives the nodes that are `open` the names of equal nodes that are `left`.
    fn find_elsewhere(&mut self, left: &mut Vec<Found>, open: &mut Vec<Found>) {
        // A copy has no position, so a node with one is only compared with others that have one.
        let groups: [fn(&Spot) -> Option<Print>; 2] = [|own| Some(own.print()), |own| (!own.placed).then_some((own.content, false))];
        for (at, group) in groups.into_iter().enumerate() {
            let old_group = |own: &Spot| if at == 0 { own.print() } else { (own.content, false) };
            let mut old: HashMap<Print, Vec<Option<usize>>> = HashMap::new();
            for (_, own) in &*left {
                old.entry(old_group(own)).or_default().push(own.name);
            }
            let mut equal: HashMap<Print, Vec<Spot>> = HashMap::new();
            open.retain(|(_, own)| {
                let Some(print) = group(own).filter(|print| old.contains_key(print)) else {
                    return true;
                };
                equal.entry(print).or_default().push(*own);
                false
            });
            for (print, nodes) in &equal {
                let names = old.get(print).map_or_else(Vec::new, |old| assigned(old, nodes.len()));
                for (own, name) in nodes.iter().zip(names) {
                    self.give(own, name);
                }
            }
            left.retain(|(_, own)| !equal.contains_key(&old_group(own)));
        }
    }

    /// Adds the nodes `after` a transform of a key that no node with a name had, other than those of `before`.
    pub(super) fn add_rekeyed(&mut self, key: &Key, before: &[Spot], after: &[Spot]) {
        self.met.insert(key.clone());
        let kind = discriminant(key);
        let (kept, now): (Vec<Spot>, Vec<Spot>) = after.iter().partition(|own| own.name.is_some());
        let mut old: HashMap<Print, Vec<Spot>> = HashMap::new();
        for own in before {
            old.entry(own.print()).or_default().push(*own);
        }
        let mut open: HashMap<u64, Vec<Spot>> = HashMap::new();
        for own in now {
            if old.get_mut(&own.print()).and_then(Vec::pop).is_none() {
                open.entry(own.content).or_default().push(own);
            }
        }
        for (content, nodes) in open {
            // The transform took the positions of these. Only where one more is equal now, a place tells which is new.
            match old.get_mut(&(content, true)) {
                Some(old) if old.len() >= nodes.len() => old.truncate(old.len() - nodes.len()),
                _ => self.open.extend(nodes.into_iter().map(|own| (kind, own))),
            }
        }
        self.kept.extend(kept.into_iter().map(|own| (kind, own)));
        self.left.extend(old.into_values().flatten().map(|own| (kind, own)));
    }

    /// Gives a node that a transform edited the name of the one that stood in its place. A node elsewhere is a new one.
    pub(super) fn find_in_place(&mut self) {
        if self.open.is_empty() {
            return;
        }
        // A node that kept its name is not lost, whatever key it has now.
        let pairs = self.both.aligned(Around::Any, &self.left, &self.kept, |old, own| old.name == own.name);
        take_out(&pairs, &mut self.left, &mut self.kept);
        self.drop_kept();
        // A transform can also change the kind of a block around the node.
        for around in [Around::Same, Around::Any] {
            let pairs = self.both.aligned(around, &self.left, &self.open, |_, _| true);
            for (old, own) in &pairs {
                self.give(own, old.name);
            }
            take_out(&pairs, &mut self.left, &mut self.open);
        }
    }

    /// Takes out the nodes that as many others with their name can be.
    fn drop_kept(&mut self) {
        let mut counts: HashMap<_, usize> = HashMap::new();
        for (kind, own) in &self.kept {
            *counts.entry((*kind, own.name)).or_default() += 1;
        }
        let mut left: HashMap<_, usize> = HashMap::new();
        for (kind, own) in &self.left {
            *left.entry((*kind, own.name)).or_default() += 1;
        }
        self.left.retain(|(kind, own)| {
            let name = (*kind, own.name);
            counts.get(&name) < left.get(&name)
        });
    }
}

/// The first and the last number of a node from which on the places can count from the end. A transform that adds or removes blocks leaves the
/// places before them from the start, and those behind them from the end.
fn splits([start, end]: &[Vec<(Spot, Spot)>; 2]) -> [usize; 2] {
    let fit = |(old, own): &(Spot, Spot)| if old.content == own.content { 2_i64 } else { 1 };
    let mut change: BTreeMap<usize, i64> = BTreeMap::new();
    for pair in start {
        *change.entry(pair.1.number).or_default() += fit(pair);
    }
    for pair in end {
        *change.entry(pair.1.number).or_default() -= fit(pair);
    }
    // While a node of before is in both parts, it fits only once.
    let ends: HashMap<_, _> = end.iter().map(|pair| (pair.0.number, pair)).collect();
    for pair in start {
        if let Some(twin) = ends.get(&pair.0.number).filter(|twin| twin.1.number > pair.1.number) {
            let twice = fit(pair).min(fit(twin));
            *change.entry(pair.1.number).or_default() -= twice;
            *change.entry(twin.1.number).or_default() += twice;
        }
    }
    let (mut fits, mut best, mut splits) = (0, 0, [0, 0]);
    for (number, change) in change {
        fits += change;
        if fits > best {
            (best, splits) = (fits, [number + 1; 2]);
        } else if fits == best {
            splits[1] = number + 1;
        }
    }
    splits
}

/// The names of `count` equal nodes, which had the names `old`. Where that is open, a node that may have had no name stays
/// without one.
fn assigned(old: &[Option<usize>], count: usize) -> Vec<Option<usize>> {
    let equal = old.iter().all(|name| Some(name) == old.first());
    if old.len() != count && !equal && !old.iter().all(Option::is_some) {
        return vec![None; count];
    }
    let last = old.last().copied().flatten();
    let names = old.iter().copied().chain(std::iter::repeat(last));
    names.take(count).collect()
}

/// The name of a node, and its [`Print`] where that counts.
type Part = (Option<usize>, Option<Print>);

/// The nodes of `before` without one for each node of `after` that kept its name, and those of `after` that had another key.
fn without_kept(before: &[Spot], after: &[Spot]) -> (Vec<Spot>, Vec<Spot>) {
    let mut left = before.to_vec();
    let mut kept: Vec<Spot> = after.iter().filter(|own| own.name.is_some()).copied().collect();
    let parts: [fn(&Spot) -> Part; 2] = [|own| (own.name, Some(own.print())), |own| (own.name, None)];
    for part in parts {
        let mut counts: HashMap<_, usize> = HashMap::new();
        for own in &kept {
            *counts.entry(part(own)).or_default() += 1;
        }
        let mut met: HashMap<_, usize> = HashMap::new();
        left.retain(|own| {
            let count = counts.get_mut(&part(own)).filter(|count| **count > 0);
            count.is_none_or(|count| {
                *count -= 1;
                *met.entry(part(own)).or_default() += 1;
                false
            })
        });
        kept.retain(|own| {
            let count = met.get_mut(&part(own)).filter(|count| **count > 0);
            count.is_none_or(|count| {
                *count -= 1;
                false
            })
        });
    }
    (left, kept)
}
