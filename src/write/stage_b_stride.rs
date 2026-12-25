//! The rounds of a kind rescue (C2-W-088) that ask for the same characters of texts at a fixed distance from each other,
//! as one level of a nest per round does (carve-rs#6214), and what the coming rounds ask for. The history of rounds here
//! also feeds the turns of `stage_b_scan.rs`.

use super::super::check::Check;
use super::super::node::{N, for_each_slot, id, text};
use super::super::state::Writer;
use super::scan::{self, Look, MAX_ROUNDS};
use super::walk::Stream;
use crate::ast::NodeKind;
use crate::hash::AddrMap;
use crate::view::Arr;
use crate::write::node::kind;
use std::collections::{HashSet, VecDeque};

/// The kind of the node above a text, and the depth of that text.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
pub(super) struct Above {
    kind: Option<NodeKind>,
    depth: usize,
}

/// The texts of a group in source order.
pub(super) struct Texts<'t> {
    all: Vec<(N<'t>, Above)>,
    places: AddrMap<usize, usize>,
}

impl<'t> Texts<'t> {
    fn of(group: Arr<'t>) -> Self {
        let mut all = Vec::new();
        let mut pending: Vec<_> = group.iter().map(|node| (node, Above::default())).collect();
        pending.reverse();
        while let Some((node, above)) = pending.pop() {
            if kind(node) == NodeKind::Text {
                all.push((node, above));
                continue;
            }
            let first = pending.len();
            let above = Above {
                kind: Some(kind(node)),
                depth: above.depth + 1,
            };
            for_each_slot(node, true, &mut |slot, _, _| {
                pending.extend(slot.iter().map(|below| (below, above)));
            });
            if let Some(below) = pending.get_mut(first..) {
                below.reverse();
            }
        }
        let places = all
            .iter()
            .enumerate()
            .map(|(k, (n, _))| (id(*n), k))
            .collect();
        Self { all, places }
    }

    fn places(&self, asked: impl Iterator<Item = (N<'t>, usize)>) -> Option<Vec<Asked>> {
        let mut places: Vec<Asked> = asked
            .map(|(node, at)| Some((*self.places.get(&id(node))?, at)))
            .collect::<Option<_>>()?;
        places.sort_unstable();
        Some(places)
    }

    pub(super) fn get(&self, place: usize) -> Option<N<'t>> {
        self.all.get(place).map(|(node, _)| *node)
    }

    pub(super) fn above(&self, place: usize) -> Above {
        self.all
            .get(place)
            .map_or_else(Above::default, |(_, above)| *above)
    }
}

/// One escape of a round: the place of its text and its offset there.
pub(super) type Asked = (usize, usize);

/// The last rounds, the latest one last, each in source order and empty where it asked for more than escapes.
#[derive(Default)]
pub(super) struct StrideWalk<'t> {
    texts: Option<Texts<'t>>,
    rounds: VecDeque<Vec<Asked>>,
    /// The looks of the characters that parsed rounds asked for.
    known: HashSet<Look>,
}

impl<'t> StrideWalk<'t> {
    pub(super) fn push(&mut self, group: Arr<'t>, failed: &Check<'t>) {
        let now = self.places(group, failed);
        self.learn(&now);
        self.keep(now);
    }

    /// Adds the escapes of a round a jump took.
    pub(super) fn push_taken(&mut self, asked: impl Iterator<Item = (N<'t>, usize)>) {
        let now = self.texts.as_ref().and_then(|texts| texts.places(asked));
        self.keep(now.unwrap_or_default());
    }

    fn learn(&mut self, asked: &[Asked]) {
        if let Some(texts) = &self.texts {
            self.known
                .extend(asked.iter().filter_map(|&one| Look::of(texts, one)));
        }
    }

    fn keep(&mut self, round: Vec<Asked>) {
        if self.rounds.len() == MAX_ROUNDS {
            self.rounds.pop_front();
        }
        self.rounds.push_back(round);
    }

    fn places(&mut self, group: Arr<'t>, failed: &Check<'t>) -> Vec<Asked> {
        if !failed.forms.is_empty() || !failed.retracted.is_empty() {
            return Vec::new();
        }
        let texts = self.texts.get_or_insert_with(|| Texts::of(group));
        texts
            .places(failed.escapes.iter().copied())
            .unwrap_or_default()
    }

    /// The characters each escape of `failed` leads to, where it stands as far behind that of the round before it as
    /// that one behind its own.
    pub(super) fn streams(
        &mut self,
        w: &Writer<'t>,
        group: Arr<'t>,
        failed: &Check<'t>,
    ) -> Option<Vec<Stream<'t>>> {
        let (earlier, last) = self.last_two()?;
        if last.is_empty() || earlier.len() != last.len() || failed.escapes.len() != last.len() {
            return None;
        }
        let now = self.places(group, failed);
        let texts = self.texts.as_ref()?;
        let (earlier, last) = self.last_two()?;
        let steps = earlier.iter().zip(last).zip(&now);
        steps
            .map(|((earlier, last), now)| texts.stream(w, [earlier, last, now]))
            .collect()
    }

    fn last_two(&self) -> Option<(&Vec<Asked>, &Vec<Asked>)> {
        let mut latest = self.rounds.iter().rev();
        let last = latest.next()?;
        Some((latest.next()?, last))
    }

    /// The streams of the turns the last rounds and `failed` take.
    pub(super) fn turns(
        &mut self,
        w: &Writer<'t>,
        group: Arr<'t>,
        failed: &Check<'t>,
    ) -> Option<Vec<Vec<Stream<'t>>>> {
        if self.rounds.len() < 2 {
            return None;
        }
        let now = self.places(group, failed);
        self.learn(&now);
        scan::turns(w, self.texts.as_ref()?, &self.known, &self.rounds, &now)
    }
}

impl<'t> Texts<'t> {
    fn stream(&self, w: &Writer<'t>, asked: [&Asked; 3]) -> Option<Stream<'t>> {
        let [first, second, (place, at)] = asked;
        let step = distance(first.0, second.0)?;
        let steady = step != 0
            && distance(second.0, *place) == Some(step)
            && [first.1, second.1] == [*at; 2];
        let wanted = text(self.get(*place)?).as_bytes().get(*at)?;
        steady.then(|| {
            std::iter::successors(Some(*place), |k| k.checked_add_signed(step))
                .map_while(|k| self.get(k))
                .take_while(|node| {
                    text(*node).as_bytes().get(*at) == Some(wanted)
                        && w.escapes_of(*node).binary_search(at).is_err()
                })
                .map(|node| (node, *at))
                .collect()
        })
    }
}

fn distance(from: usize, to: usize) -> Option<isize> {
    isize::try_from(to).ok()?.checked_sub_unsigned(from)
}
