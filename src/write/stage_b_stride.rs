//! The rounds of a kind rescue (C2-W-088) that ask for the same characters of texts at a fixed distance from each other,
//! as one level of a nest per round does (carve-rs#6214), and what the coming rounds ask for.

use super::super::check::Check;
use super::super::node::{N, for_each_slot, id, text};
use super::super::state::Writer;
use super::walk::Stream;
use crate::ast::NodeKind;
use crate::hash::AddrMap;
use crate::view::Arr;
use crate::write::node::kind;

/// The texts of a group in source order.
struct Texts<'t> {
    all: Vec<N<'t>>,
    places: AddrMap<usize, usize>,
}

impl<'t> Texts<'t> {
    fn of(group: Arr<'t>) -> Self {
        let mut all = Vec::new();
        let mut pending: Vec<_> = group.iter().collect();
        pending.reverse();
        while let Some(node) = pending.pop() {
            if kind(node) == NodeKind::Text {
                all.push(node);
                continue;
            }
            let first = pending.len();
            for_each_slot(node, true, &mut |slot, _, _| pending.extend(slot.iter()));
            if let Some(below) = pending.get_mut(first..) {
                below.reverse();
            }
        }
        let places = all.iter().enumerate().map(|(k, n)| (id(*n), k)).collect();
        Self { all, places }
    }
}

/// One escape of a round: the place of its text and its offset there.
type Asked = (usize, usize);

/// The last two rounds, the later one last, each empty where it asked for more than escapes.
#[derive(Default)]
pub(super) struct StrideWalk<'t> {
    texts: Option<Texts<'t>>,
    rounds: [Vec<Asked>; 2],
}

impl<'t> StrideWalk<'t> {
    pub(super) fn push(&mut self, group: Arr<'t>, failed: &Check<'t>) {
        let now = self.places(group, failed);
        self.rounds.rotate_left(1);
        if let Some(last) = self.rounds.last_mut() {
            *last = now;
        }
    }

    pub(super) fn forget(&mut self) {
        self.rounds = Default::default();
    }

    fn places(&mut self, group: Arr<'t>, failed: &Check<'t>) -> Vec<Asked> {
        if !failed.forms.is_empty() || !failed.retracted.is_empty() {
            return Vec::new();
        }
        let texts = self.texts.get_or_insert_with(|| Texts::of(group));
        failed
            .escapes
            .iter()
            .map(|(node, at)| Some((*texts.places.get(&id(*node))?, *at)))
            .collect::<Option<_>>()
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
        let [earlier, last] = &self.rounds;
        if last.is_empty() || earlier.len() != last.len() || failed.escapes.len() != last.len() {
            return None;
        }
        let now = self.places(group, failed);
        let texts = self.texts.as_ref()?;
        let [earlier, last] = &self.rounds;
        let steps = earlier.iter().zip(last).zip(&now);
        steps
            .map(|((earlier, last), now)| texts.stream(w, [earlier, last, now]))
            .collect()
    }
}

impl<'t> Texts<'t> {
    fn stream(&self, w: &Writer<'t>, asked: [&Asked; 3]) -> Option<Stream<'t>> {
        let [first, second, (place, at)] = asked;
        let step = distance(first.0, second.0)?;
        let steady = step != 0
            && distance(second.0, *place) == Some(step)
            && [first.1, second.1] == [*at; 2];
        let wanted = text(*self.all.get(*place)?).as_bytes().get(*at)?;
        steady.then(|| {
            std::iter::successors(Some(*place), |k| k.checked_add_signed(step))
                .map_while(|k| self.all.get(k))
                .take_while(|node| {
                    text(**node).as_bytes().get(*at) == Some(wanted)
                        && w.escapes_of(**node).binary_search(at).is_err()
                })
                .map(|node| (*node, *at))
                .collect()
        })
    }
}

fn distance(from: usize, to: usize) -> Option<isize> {
    isize::try_from(to).ok()?.checked_sub_unsigned(from)
}
