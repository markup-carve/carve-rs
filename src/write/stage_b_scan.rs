//! The rounds of a kind rescue (C2-W-088) that ask for one character each, by turns of up to four, where each turn goes on
//! at the next bare character of its kind in the texts of the group (carve#8683). The distance may change from round to
//! round, as it does with line breaks at uneven places.

use super::super::node::{N, text};
use super::super::state::Writer;
use super::stride::{Asked, Texts};
use super::walk::{MAX_PERIOD, Stream};
use std::collections::{HashSet, VecDeque};

/// The most rounds before the current one that a prediction reads.
pub(super) const MAX_ROUNDS: usize = 2 * MAX_PERIOD;

/// Which characters of the same byte a turn takes.
#[derive(Clone, Copy)]
enum Within {
    All,
    /// Those of texts at the same depth.
    SameDepth,
    /// Those of texts below the same kind of node.
    SameParent,
    /// Those at the same offset of texts below the same kind of node.
    SameOffset,
}

/// The order in which a turn goes through the texts, and through the offsets of one text.
#[derive(Clone, Copy)]
struct Scan {
    texts_forward: bool,
    offsets_forward: bool,
    within: Within,
}

impl Scan {
    /// Every scan, the least restricted first: a scan that leaves nothing out has the most evidence behind it.
    fn all() -> impl Iterator<Item = Self> {
        [
            Within::All,
            Within::SameDepth,
            Within::SameParent,
            Within::SameOffset,
        ]
        .into_iter()
        .flat_map(|within| {
            [(true, false), (true, true), (false, false), (false, true)].map(
                |(texts_forward, offsets_forward)| Self {
                    texts_forward,
                    offsets_forward,
                    within,
                },
            )
        })
    }

    /// The characters this scan reaches from `from` on, without it, that are bare or `known`.
    fn behind<'a, 't>(
        self,
        w: &'a Writer<'t>,
        texts: &'a Texts<'t>,
        from: Asked,
        known: Option<Asked>,
    ) -> impl Iterator<Item = Asked> + use<'a, 't> {
        let (start, at) = from;
        let above = texts.above(start);
        let wanted = texts
            .get(start)
            .and_then(|node| text(node).as_bytes().get(at))
            .copied();
        let step = if self.texts_forward { 1 } else { -1 };
        std::iter::successors(Some(start), move |k| k.checked_add_signed(step))
            .map_while(move |k| Some((k, texts.get(k)?)))
            .filter(move |(k, _)| match self.within {
                Within::All => true,
                Within::SameDepth => texts.above(*k).depth == above.depth,
                Within::SameParent | Within::SameOffset => texts.above(*k) == above,
            })
            .flat_map(move |(k, node)| {
                let value = text(node).as_bytes();
                let (first, end) = match self.within {
                    Within::SameOffset => (at, at + 1),
                    _ if k != start => (0, value.len()),
                    _ if self.offsets_forward => (at + 1, value.len()),
                    _ => (0, at),
                };
                let held = w.escapes_of(node);
                let count = end.min(value.len()).saturating_sub(first);
                (0..count)
                    .map(move |i| {
                        if self.offsets_forward {
                            first + i
                        } else {
                            first + count - 1 - i
                        }
                    })
                    .filter(move |offset| value.get(*offset).copied() == wanted)
                    .map(move |offset| (k, offset))
                    .filter(move |&asked| {
                        asked != from
                            && (Some(asked) == known || held.binary_search(&asked.1).is_err())
                    })
            })
    }

    /// How many of the last `steps` this scan explains, from the latest one back.
    fn explains<'t>(self, w: &Writer<'t>, texts: &Texts<'t>, steps: &[Asked]) -> usize {
        let leads = |from, to| self.behind(w, texts, from, Some(to)).next() == Some(to);
        steps
            .windows(2)
            .rev()
            .take_while(|pair| matches!(pair, [from, to] if leads(*from, *to)))
            .count()
    }

    /// The scan that explains the most of `steps`, but at least the last `least` ones.
    fn of<'t>(w: &Writer<'t>, texts: &Texts<'t>, steps: &[Asked], least: usize) -> Option<Self> {
        let mut best = None;
        let mut most = least.checked_sub(1)?;
        for scan in Self::all() {
            let explained = scan.explains(w, texts, steps);
            if explained > most {
                (best, most) = (Some(scan), explained);
            }
        }
        best
    }
}

/// The stream of each turn, where the round that asks for `now` goes on as the rounds before it did.
pub(super) fn turns<'t>(
    w: &Writer<'t>,
    texts: &Texts<'t>,
    rounds: &VecDeque<Vec<Asked>>,
    now: Asked,
) -> Option<Vec<Vec<Stream<'t>>>> {
    // The rounds back to the last one that asked for more than one character.
    let mut asked: Vec<Asked> = std::iter::once(Some(now))
        .chain(rounds.iter().rev().map(|round| match round.as_slice() {
            [one] => Some(*one),
            _ => None,
        }))
        .map_while(|one| one)
        .collect();
    asked.reverse();
    (1..=MAX_PERIOD).find_map(|period| {
        // The current turn shows two steps, each other turn one.
        let oldest = asked.len().checked_sub(2 * period + 1)?;
        let streams: Vec<Stream<'t>> = (0..period)
            .map(|turn| {
                // The turn of the current round starts at its character, which is bare; the others go on behind theirs.
                let steps: Vec<Asked> = asked
                    .iter()
                    .skip((oldest + turn) % period)
                    .step_by(period)
                    .copied()
                    .collect();
                let last = *steps.last()?;
                let scan = Scan::of(w, texts, &steps, if turn == 0 { 2 } else { 1 })?;
                let own = (turn == 0).then_some(last);
                own.into_iter()
                    .chain(scan.behind(w, texts, last, None))
                    .map(|(k, at)| Some((texts.get(k)?, at)))
                    .collect()
            })
            .collect::<Option<_>>()?;
        distinct(&streams).then(|| streams.into_iter().map(|stream| vec![stream]).collect())
    })
}

/// Whether no two turns take the same character.
fn distinct(streams: &[Stream<'_>]) -> bool {
    let mut taken = HashSet::new();
    streams.len() == 1
        || streams
            .iter()
            .flatten()
            .all(|&(node, at): &(N<'_>, usize)| taken.insert((super::super::node::id(node), at)))
}
