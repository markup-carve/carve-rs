//! The rounds of a kind rescue (C2-W-088) that ask for a few characters each, by turns, where each character of a turn goes
//! on at the next bare one of its kind in the texts of the group (carve#8683). The distance may change from round to
//! round, as it does with line breaks at uneven places. One brace before several closers takes a turn for some of them
//! and one round for others, so the rounds of a cycle may differ in size (carve#8746).

use super::super::node::text;
use super::super::state::Writer;
use super::stride::{Above, Asked, Texts};
use super::walk::Stream;
use std::collections::{HashSet, VecDeque};

/// The most turns after which the rounds may start over.
const MAX_TURNS: usize = 64;

/// The most rounds before the current one that a prediction reads.
pub(super) const MAX_ROUNDS: usize = 2 * MAX_TURNS;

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

/// The streams of each turn, one per character it asks for, where the round that asks for `now` goes on as the rounds
/// before it did.
pub(super) fn turns<'t>(
    w: &Writer<'t>,
    texts: &Texts<'t>,
    known: &HashSet<Look>,
    rounds: &VecDeque<Vec<Asked>>,
    now: &[Asked],
) -> Option<Vec<Vec<Stream<'t>>>> {
    // The rounds back to the last one that asked for more than escapes.
    let mut asked: Vec<&[Asked]> = std::iter::once(now)
        .chain(rounds.iter().rev().map(Vec::as_slice))
        .take_while(|round| !round.is_empty())
        .collect();
    asked.reverse();
    (1..=MAX_TURNS).find_map(|period| {
        // The current turn shows two steps, each other turn one.
        let oldest = asked.len().checked_sub(2 * period + 1)?;
        let cycles = asked.get(oldest..)?;
        if !repeats(texts, cycles, period) {
            return None;
        }
        let scans = (0..period)
            .map(|turn| {
                // The turn of the current round starts at its characters.
                let steps: Vec<&[Asked]> = asked
                    .iter()
                    .skip((oldest + turn) % period)
                    .step_by(period)
                    .copied()
                    .collect();
                ways_on(w, texts, known, &steps, if turn == 0 { 2 } else { 1 })
            })
            .collect::<Option<Vec<_>>>()?;
        deal(texts, now, scans)
    })
}

/// Whether each round asks for the same bytes as the one `period` rounds before it.
fn repeats(texts: &Texts<'_>, rounds: &[&[Asked]], period: usize) -> bool {
    let bytes = |round: &[Asked]| -> Vec<Option<u8>> {
        round
            .iter()
            .map(|&(k, at)| text(texts.get(k)?).as_bytes().get(at).copied())
            .collect()
    };
    let later = rounds.iter().skip(period);
    rounds
        .iter()
        .zip(later)
        .all(|(earlier, later)| earlier.len() == later.len() && bytes(earlier) == bytes(later))
}

/// For each character of a turn, what its scan reaches behind the last one it asked for: of the scans that explain at
/// least `least` of the last steps the first that explains the most.
fn ways_on<'a, 't>(
    w: &'a Writer<'t>,
    texts: &'a Texts<'t>,
    known: &'a HashSet<Look>,
    steps: &[&[Asked]],
    least: usize,
) -> Option<Vec<impl Iterator<Item = Asked> + use<'a, 't>>> {
    let last = steps.last()?;
    (0..last.len())
        .map(|slot| {
            let behind = steps.iter().rev();
            let mut own: Vec<Asked> = behind
                .map_while(|round| (round.len() == last.len()).then(|| round.get(slot).copied())?)
                .collect();
            own.reverse();
            let (explained, scan) = Scan::all(w, texts, known)
                .map(|scan| (scan.explains(&own), scan))
                .reduce(|best, next| if next.0 > best.0 { next } else { best })?;
            (explained >= least).then(|| Some(scan.behind(*own.last()?, None)))?
        })
        .collect()
}

/// Deals the coming characters to the turns in the order of the rounds, each to the first that reaches it, up to the
/// first round that does not find all of its own.
fn deal<'t>(
    texts: &Texts<'t>,
    now: &[Asked],
    mut turns: Vec<Vec<impl Iterator<Item = Asked>>>,
) -> Option<Vec<Vec<Stream<'t>>>> {
    let mut dealt: HashSet<Asked> = now.iter().copied().collect();
    let mut streams: Vec<Vec<Stream<'t>>> = turns
        .iter()
        .map(|turn| turn.iter().map(|_| Stream::new()).collect())
        .collect();
    let mut round = now.to_vec();
    for turn in (0..turns.len()).cycle().skip(1) {
        let taker = (turn + streams.len() - 1) % streams.len();
        for (stream, &(k, at)) in streams.get_mut(taker)?.iter_mut().zip(&round) {
            stream.push((texts.get(k)?, at));
        }
        let coming = turns.get_mut(turn)?.iter_mut();
        let next: Option<Vec<Asked>> = coming
            .map(|places| places.find(|&place| dealt.insert(place)))
            .collect();
        let Some(next) = next else {
            break;
        };
        round = next;
    }
    Some(streams)
}
