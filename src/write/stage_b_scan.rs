//! The rounds of a kind rescue (C2-W-088) that ask for one character each, by turns of up to four, where each turn goes on
//! at the next bare character of its kind in the texts of the group (carve#8683). The distance may change from round to
//! round, as it does with line breaks at uneven places.

use super::super::node::{N, text};
use super::super::state::Writer;
use super::stride::{Above, Asked, Texts};
use super::walk::{MAX_PERIOD, Stream};
use std::collections::{HashSet, VecDeque};

/// The most rounds before the current one that a prediction reads.
pub(super) const MAX_ROUNDS: usize = 2 * MAX_PERIOD;

/// What stands around a character. A jump takes only characters that look like one a parsed round asked for: a round
/// it leaves out shows in the parse behind the jump, but a backslash too many reads back.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct Look {
    byte: u8,
    before: Option<u8>,
    behind: Option<u8>,
    above: Above,
}

impl Look {
    pub(super) fn of(texts: &Texts<'_>, (place, at): Asked) -> Option<Self> {
        let value = text(texts.get(place)?).as_bytes();
        // Letters and digits look alike, and so do blanks.
        let beside = |at: usize| {
            value.get(at).map(|&byte| match byte {
                b if b.is_ascii_alphanumeric() => b'a',
                b if b.is_ascii_whitespace() => b' ',
                b => b,
            })
        };
        Some(Self {
            byte: *value.get(at)?,
            before: at.checked_sub(1).and_then(beside),
            behind: beside(at + 1),
            above: texts.above(place),
        })
    }
}

/// The order in which a turn goes through the texts, and through the offsets of one text.
#[derive(Clone, Copy)]
struct Scan<'a, 't> {
    w: &'a Writer<'t>,
    texts: &'a Texts<'t>,
    /// The looks of the characters the rounds asked for.
    known: &'a HashSet<Look>,
    texts_forward: bool,
    offsets_forward: bool,
}

impl<'a, 't> Scan<'a, 't> {
    fn all(
        w: &'a Writer<'t>,
        texts: &'a Texts<'t>,
        known: &'a HashSet<Look>,
    ) -> impl Iterator<Item = Self> {
        let orders = [(true, false), (true, true), (false, false), (false, true)];
        orders
            .into_iter()
            .map(move |(texts_forward, offsets_forward)| Self {
                w,
                texts,
                known,
                texts_forward,
                offsets_forward,
            })
    }

    /// The characters of the byte at `from` this scan reaches behind it, that are bare or `asked`.
    fn behind(
        self,
        from: Asked,
        asked: Option<Asked>,
    ) -> impl Iterator<Item = Asked> + use<'a, 't> {
        let Self {
            w,
            texts,
            known,
            offsets_forward,
            ..
        } = self;
        let (start, at) = from;
        let wanted = texts
            .get(start)
            .and_then(|node| text(node).as_bytes().get(at))
            .copied();
        let step = if self.texts_forward { 1 } else { -1 };
        std::iter::successors(Some(start), move |k| k.checked_add_signed(step))
            .map_while(move |k| Some((k, texts.get(k)?)))
            .flat_map(move |(k, node)| {
                let value = text(node).as_bytes();
                let (first, end) = if k != start {
                    (0, value.len())
                } else if offsets_forward {
                    (at + 1, value.len())
                } else {
                    (0, at)
                };
                let held = w.escapes_of(node);
                let count = end.saturating_sub(first);
                (0..count)
                    .map(move |i| {
                        if offsets_forward {
                            first + i
                        } else {
                            first + count - 1 - i
                        }
                    })
                    .filter(move |offset| value.get(*offset).copied() == wanted)
                    .filter(move |offset| {
                        Some((k, *offset)) == asked || held.binary_search(offset).is_err()
                    })
                    .map(move |offset| (k, offset))
                    .filter(move |&found| {
                        Look::of(texts, found).is_some_and(|look| known.contains(&look))
                    })
            })
    }

    /// How many of the last `steps` this scan explains, from the latest one back.
    fn explains(self, steps: &[Asked]) -> usize {
        let leads = |from, to| self.behind(from, Some(to)).next() == Some(to);
        steps
            .windows(2)
            .rev()
            .take_while(|pair| matches!(pair, [from, to] if leads(*from, *to)))
            .count()
    }
}

/// The stream of each turn, where the round that asks for `now` goes on as the rounds before it did.
pub(super) fn turns<'t>(
    w: &Writer<'t>,
    texts: &Texts<'t>,
    known: &HashSet<Look>,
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
                // The scan that explains the most steps, the first one of those.
                let (explained, scan) = Scan::all(w, texts, known)
                    .map(|scan| (scan.explains(&steps), scan))
                    .reduce(|best, next| if next.0 > best.0 { next } else { best })?;
                if explained < if turn == 0 { 2 } else { 1 } {
                    return None;
                }
                let own = (turn == 0).then_some(last);
                own.into_iter()
                    .chain(scan.behind(last, None))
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
