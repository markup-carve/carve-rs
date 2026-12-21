//! Escaping a pair can free its closer to open another pair. An angle
//! escape can also enable a highlight delimiter in the following round.
//! Keep the scanner's effect on each interval of the original run.
//! Changing one delimiter then updates only its ancestors, even when it
//! displaces the pairs along the whole suffix.
use super::{Place, Scheduled, TextOffset, id};
use crate::hash::AddrMap;
use crate::lint::data_rules::writer::Round;
use crate::pair_marks::{Close, PairRule, single_step};
use std::collections::BTreeMap;

pub(in crate::write) struct SingleRun<'t> {
    pub(super) rule: PairRule,
    pub(super) source: String,
    pub(super) shift: usize,
    pub(super) places: Vec<Place<'t>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Effect {
    Empty,
    Carry,
    Open(usize),
    Report,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Interval {
    empty: Effect,
    pending: Effect,
}

impl Interval {
    const INACTIVE: Self = Self {
        empty: Effect::Empty,
        pending: Effect::Carry,
    };

    fn delimiter(text: &str, rule: PairRule, at: usize, slot: usize) -> Self {
        let (opens, close) = single_step(text, rule, at);
        Self {
            empty: if opens {
                Effect::Open(slot)
            } else {
                Effect::Empty
            },
            pending: match close {
                Close::Skip => Effect::Carry,
                Close::Discard => Effect::Empty,
                Close::Report => Effect::Report,
            },
        }
    }

    fn advance(self, incoming: Effect) -> Effect {
        match incoming {
            Effect::Report => Effect::Report,
            Effect::Empty => self.empty,
            _ if self.pending == Effect::Carry => incoming,
            _ => self.pending,
        }
    }

    fn then(self, right: Self) -> Self {
        Self {
            empty: right.advance(self.empty),
            pending: right.advance(self.pending),
        }
    }
}

struct Scan {
    base: usize,
    intervals: Vec<Interval>,
}

impl Scan {
    fn new(count: usize) -> Self {
        let base = count.next_power_of_two();
        Self {
            base,
            intervals: vec![Interval::INACTIVE; 2 * base],
        }
    }

    fn at(&self, index: usize) -> Interval {
        self.intervals
            .get(index)
            .copied()
            .unwrap_or(Interval::INACTIVE)
    }

    fn set(&mut self, slot: usize, mut interval: Interval) {
        let mut index = self.base + slot;
        while let Some(old) = self.intervals.get_mut(index) {
            if *old == interval {
                break;
            }
            *old = interval;
            if index == 1 {
                break;
            }
            index /= 2;
            interval = self.at(2 * index).then(self.at(2 * index + 1));
        }
    }

    // Only descend into intervals containing a report. A consumed closer
    // starts the following interval without a pending opener.
    fn collect(&self, index: usize, incoming: Effect, pairs: &mut Vec<(usize, usize)>) -> Effect {
        let effect = self.at(index).advance(incoming);
        if effect != Effect::Report {
            return effect;
        }
        if index >= self.base {
            if let Effect::Open(slot) = incoming {
                pairs.push((slot, index - self.base));
            }
            return Effect::Empty;
        }
        let left = self.collect(index * 2, incoming, pairs);
        self.collect(index * 2 + 1, left, pairs)
    }
}

type Key = (usize, TextOffset);

impl<'t> SingleRun<'t> {
    fn place(&self, at: usize) -> Place<'t> {
        self.places
            .get(at.checked_sub(self.shift)?)
            .copied()
            .flatten()
    }

    fn ready(&self, at: usize, rounds: &AddrMap<Key, Round>) -> Option<Round> {
        if self.rule.mark() != PairRule::HIGHLIGHT.mark()
            || self.source.as_bytes().get(at + 1) != Some(&b'<')
        {
            return Some(Round(1));
        }
        let (node, local) = self.place(at + 1)?;
        Some(Round(rounds.get(&(id(node), local))?.0 + 1))
    }

    fn masked(&self) -> std::borrow::Cow<'_, str> {
        // Mask just the neighbor, retaining the original byte coordinates.
        if self.rule.mark() == PairRule::HIGHLIGHT.mark() {
            std::borrow::Cow::Owned(self.source.replace("=<", "=\\"))
        } else {
            std::borrow::Cow::Borrowed(self.source.as_str())
        }
    }

    pub(in crate::write) fn schedule(
        &self,
        rounds: &AddrMap<Key, Round>,
        later: &mut Vec<Scheduled<'t>>,
    ) {
        let masked = self.masked();
        let mut events = BTreeMap::<Round, Vec<(usize, Interval)>>::new();
        let mut places = Vec::new();
        for (at, _) in self.source.match_indices(self.rule.mark()) {
            let Some(ready) = self.ready(at, rounds) else {
                continue;
            };
            let slot = places.len();
            let step = Interval::delimiter(&masked, self.rule, at, slot);
            if step != Interval::INACTIVE {
                events.entry(ready).or_default().push((slot, step));
                let place = self.place(at);
                if let Some((node, offset)) = place
                    && let Some(removed) = rounds.get(&(id(node), offset))
                {
                    // A simultaneous double-mark escape can retire a
                    // single closer even when this scan never opened it.
                    events
                        .entry(Round(removed.0 + 1))
                        .or_default()
                        .push((slot, Interval::INACTIVE));
                }
                places.push(place);
            }
        }
        // Round one was already collected by the ordinary lint scanner.
        let mut scan = Scan::new(places.len());
        let mut pairs = Vec::new();
        while let Some((round, changes)) = events.pop_first() {
            for (slot, step) in changes {
                scan.set(slot, step);
            }
            scan.collect(1, Effect::Empty, &mut pairs);
            for (slot, end) in pairs.drain(..) {
                let (Some(&Some(place)), Some(Some(_))) = (places.get(slot), places.get(end))
                else {
                    continue;
                };
                if round.0 > 1 {
                    later.push(Scheduled {
                        round,
                        place,
                        closer: None,
                    });
                }
                events
                    .entry(Round(round.0 + 1))
                    .or_default()
                    .push((slot, Interval::INACTIVE));
            }
        }
    }
}
