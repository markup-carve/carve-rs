//! The rounds of a kind rescue (C2-W-088) that walk nested brackets, and the brackets the coming rounds ask for.

use super::super::check::Check;
use super::super::node::{N, id, text};
use super::super::state::Writer;
use crate::write::grammar::byte;
use std::collections::{HashMap, HashSet, VecDeque};

/// The most rounds after which a walk may ask for the next bracket of the same stream.
const MAX_PERIOD: usize = 4;

/// The brackets of one text in the order the rounds ask for them.
pub(super) type Stream<'t> = (N<'t>, Vec<usize>);

type Brackets<'t> = Vec<(N<'t>, usize)>;

/// The brackets the last rounds asked for, the oldest first. A round that asks for anything else starts it again.
#[derive(Default)]
pub(super) struct History<'t> {
    rounds: VecDeque<Brackets<'t>>,
}

impl<'t> History<'t> {
    pub(super) fn push(&mut self, failed: &Check<'t>) {
        if !asks_brackets(failed) {
            self.rounds.clear();
            return;
        }
        if self.rounds.len() == MAX_PERIOD {
            self.rounds.pop_front();
        }
        self.rounds.push_back(failed.escapes.clone());
    }

    /// The streams of each phase, where the round `failed` asks for the brackets that follow those of an earlier
    /// round. The rounds since that one are the other phases.
    pub(super) fn walk(&self, w: &Writer<'t>, failed: &Check<'t>) -> Option<Vec<Vec<Stream<'t>>>> {
        if self.rounds.is_empty() || !asks_brackets(failed) {
            return None;
        }
        (1..=self.rounds.len()).find_map(|period| {
            let earlier = self.rounds.range(self.rounds.len() - period..);
            let mut starts: Vec<&Brackets<'t>> = earlier.collect();
            let before = std::mem::replace(starts.first_mut()?, &failed.escapes);
            follows(w, before, &failed.escapes).then(|| streams(w, &starts))
        })
    }
}

fn asks_brackets(failed: &Check<'_>) -> bool {
    !failed.escapes.is_empty()
        && failed.forms.is_empty()
        && failed.retracted.is_empty()
        && failed
            .escapes
            .iter()
            .all(|(node, at)| bracket(*node, *at).is_some())
}

fn bracket(node: N<'_>, at: usize) -> Option<u8> {
    let found = text(node).as_bytes().get(at).copied();
    found.filter(|b| matches!(*b, byte::LBRACKET | byte::RBRACKET))
}

/// The bare brackets of the kind at `at` behind it in its text, up to `stop` or a bracket of the other kind, which
/// ends that side of the nest.
fn behind<'w, 't>(
    w: &'w Writer<'t>,
    node: N<'t>,
    at: usize,
    stop: usize,
) -> impl Iterator<Item = usize> + 'w {
    let value = text(node).as_bytes();
    let held = w.escapes_of(node);
    let wanted = bracket(node, at);
    (at + 1..stop.min(value.len()))
        .map(move |k| (k, bracket(node, k)))
        .filter(|(_, found)| found.is_some())
        .take_while(move |(_, found)| *found == wanted)
        .map(|(k, _)| k)
        .filter(move |k| held.binary_search(k).is_err())
}

/// Whether each of `asked` is the next bare bracket behind one of `before`. Each search goes back to the nearest bare
/// bracket at most, so those of one round never read a bracket twice.
fn follows<'t>(w: &Writer<'t>, before: &Brackets<'t>, asked: &Brackets<'t>) -> bool {
    let before: HashSet<_> = before.iter().map(|(node, at)| (id(*node), *at)).collect();
    asked.iter().all(|&(node, at)| {
        let held = w.escapes_of(node);
        (0..at)
            .rev()
            .filter_map(|k| Some((k, bracket(node, k)?)))
            .find_map(|(k, found)| {
                if Some(found) != bracket(node, at) {
                    Some(false)
                } else if before.contains(&(id(node), k)) {
                    Some(true)
                } else {
                    held.binary_search(&k).is_err().then_some(false)
                }
            })
            .unwrap_or(false)
    })
}

/// One phase per round of `starts`. A stream ends at the next start in its text, so no two share a bracket. The first
/// phase starts at brackets no round has escaped yet, the others behind escaped ones.
fn streams<'t>(w: &Writer<'t>, starts: &[&Brackets<'t>]) -> Vec<Vec<Stream<'t>>> {
    let mut places: HashMap<(usize, Option<u8>), Vec<usize>> = HashMap::new();
    for &(node, at) in starts.iter().copied().flatten() {
        let key = (id(node), bracket(node, at));
        places.entry(key).or_default().push(at);
    }
    for offsets in places.values_mut() {
        offsets.sort_unstable();
    }
    let stop = |node: N<'t>, at: usize| {
        let offsets = places.get(&(id(node), bracket(node, at)));
        offsets
            .and_then(|o| o.get(o.partition_point(|&start| start <= at)))
            .copied()
            .unwrap_or(usize::MAX)
    };
    starts
        .iter()
        .enumerate()
        .map(|(phase, brackets)| {
            brackets
                .iter()
                .map(|&(node, at)| {
                    let own = (phase == 0).then_some(at);
                    let rest = behind(w, node, at, stop(node, at));
                    (node, own.into_iter().chain(rest).collect())
                })
                .collect()
        })
        .collect()
}
