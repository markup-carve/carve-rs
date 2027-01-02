//! Finds the nodes of a view that named a file again in the view that a document transform returned without their names
//! (C2-N-092).

use crate::ast::owned::{Document, Node};
use crate::ast::preorder::{Lists, View, reverse_from};
use crate::resolve::files::{CONTENT, OWN};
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
            let place = [(start, at), (end, from_end)].map(|own| self.state.hash_one(own));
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
fn places(state: &RandomState, view: &Document) -> Vec<Place> {
    let last = view.children.len();
    let mut walk = Places { state, open: vec![(&view.children[..], [0; 2], 0)] };
    let nodes = std::iter::from_fn(|| walk.next(last));
    nodes.filter(|(n, _)| Key::of(n).is_some()).map(|(_, place)| place).collect()
}

/// The names that a transform took, by the number of the node, and what is left to compare.
#[derive(Default)]
pub(super) struct Lost {
    pub(super) names: HashMap<usize, usize>,
    /// The nodes of before that are not found again, also those without a name.
    left: Vec<(Discriminant<Key>, Spot)>,
    /// The nodes without a name that equal none of before.
    open: Vec<(Discriminant<Key>, Spot)>,
    /// The nodes that kept their name but had another key.
    kept: Vec<(Discriminant<Key>, Spot)>,
    met: HashSet<Key>,
}

impl Lost {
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
        let (mut left, kept) = without_kept(before, after);
        let mut open: Vec<Spot> = after.iter().filter(|own| own.name.is_none()).copied().collect();
        // A copy has no position, so a node with one is only compared with others that have one.
        let groups: [fn(&Spot) -> Option<Print>; 2] = [|own| Some(own.print()), |own| (!own.placed).then_some((own.content, false))];
        for (at, group) in groups.into_iter().enumerate() {
            let old_group = |own: &Spot| if at == 0 { own.print() } else { (own.content, false) };
            let mut old: HashMap<Print, Vec<Option<usize>>> = HashMap::new();
            for own in &left {
                old.entry(old_group(own)).or_default().push(own.name);
            }
            let mut equal: HashMap<Print, Vec<Spot>> = HashMap::new();
            open.retain(|own| {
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
            left.retain(|own| !equal.contains_key(&old_group(own)));
        }
        let kind = discriminant(key);
        self.kept.extend(kept.into_iter().map(|own| (kind, own)));
        self.left.extend(left.into_iter().map(|own| (kind, own)));
        self.open.extend(open.into_iter().map(|own| (kind, own)));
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
    pub(super) fn find_in_place(&mut self, state: &RandomState, before: &Document, after: &Document) {
        if self.open.is_empty() {
            return;
        }
        let (before, after) = (places(state, before), places(state, after));
        // A node that kept its name is not lost, whatever key it has now.
        for kept in [true, false] {
            let pairs = [0, 1].map(|side| self.pairs(&before, &after, side, kept));
            let split = split(&pairs);
            let [start, end] = &pairs;
            let start = start.iter().filter(|(_, own)| own.number < split);
            let end = end.iter().filter(|(_, own)| own.number >= split);
            let (mut gone, mut found) = (HashSet::new(), HashSet::new());
            for (old, own) in start.chain(end) {
                if gone.contains(&old.number) || found.contains(&own.number) {
                    continue;
                }
                gone.insert(old.number);
                found.insert(own.number);
                if !kept {
                    self.give(own, old.name);
                }
            }
            self.left.retain(|(_, own)| !gone.contains(&own.number));
            self.kept.retain(|(_, own)| !found.contains(&own.number));
            if kept {
                self.drop_kept();
            }
        }
    }

    /// The nodes that are left, each with the one of after in its place, counted from one side.
    fn pairs(&self, before: &[Place], after: &[Place], side: usize, kept: bool) -> Vec<(Spot, Spot)> {
        let at = |places: &[Place], own: &Spot| places.get(own.number).and_then(|place| place.get(side)).copied();
        let old = self.left.iter().map(|(kind, own)| ((*kind, at(before, own)), *own));
        let old: HashMap<_, Spot> = old.collect();
        let nodes = if kept { &self.kept } else { &self.open };
        let pairs = nodes.iter().filter_map(|(kind, own)| Some((*old.get(&(*kind, at(after, own)))?, *own)));
        pairs.filter(|(old, own)| old.can_become(own) && (!kept || old.name == own.name)).collect()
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

/// The number of the node from which on the places count from the end. A transform that adds or removes blocks leaves the
/// places before them from the start, and those behind them from the end.
fn split([start, end]: &[Vec<(Spot, Spot)>; 2]) -> usize {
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
    let (mut fits, mut best, mut split) = (0, 0, 0);
    for (number, change) in change {
        fits += change;
        if fits >= best {
            (best, split) = (fits, number + 1);
        }
    }
    split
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
