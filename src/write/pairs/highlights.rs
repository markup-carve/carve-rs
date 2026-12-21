//! An angle escape can enable a highlight opener or closer in the next
//! round. Keep the scanner's effect on each interval of the original run.
//! Changing one delimiter then updates only its ancestors, even when it
//! displaces the pairs along the whole suffix.
use super::{Place, Requests, Scheduled, TextOffset, id};
use crate::hash::{AddrMap, AddrSet};
use crate::lint::data_rules::writer::Round;
use crate::pair_marks::{Close, PairRule, highlight_step};
use std::collections::BTreeMap;

pub(super) struct HighlightRun<'t> {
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

    fn delimiter(text: &str, at: usize, slot: usize) -> Self {
        let (opens, close) = highlight_step(text, at);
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

impl<'t> HighlightRun<'t> {
    fn place(&self, at: usize) -> Place<'t> {
        self.places
            .get(at.checked_sub(self.shift)?)
            .copied()
            .flatten()
    }

    fn ready(&self, at: usize, rounds: &AddrMap<Key, Round>) -> Option<Round> {
        if self.source.as_bytes().get(at + 1) != Some(&b'<') {
            return Some(Round(1));
        }
        let (node, local) = self.place(at + 1)?;
        Some(Round(rounds.get(&(id(node), local))?.0 + 1))
    }

    fn schedule(
        &self,
        rounds: &AddrMap<Key, Round>,
        displaced: &mut AddrSet<Key>,
        later: &mut Vec<Scheduled<'t>>,
    ) {
        // Mask just the neighbor, retaining the original byte coordinates.
        let masked = self.source.replace("=<", "=\\");
        let mut events = BTreeMap::<Round, Vec<(usize, Interval)>>::new();
        let mut places = Vec::new();
        for (at, _) in self.source.match_indices(PairRule::HIGHLIGHT.mark()) {
            let Some(ready) = self.ready(at, rounds) else {
                continue;
            };
            let slot = places.len();
            let step = Interval::delimiter(&masked, at, slot);
            if step != Interval::INACTIVE {
                events.entry(ready).or_default().push((slot, step));
                places.push(self.place(at));
            }
        }
        if events.keys().all(|round| round.0 == 1) {
            return;
        }
        // The dynamic scan replaces all later static pairs in this run.
        // Round one was already collected by the ordinary lint scanner.
        displaced.extend(places.iter().flatten().map(|&(node, at)| (id(node), at)));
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

impl Requests<'_> {
    pub(in crate::write) fn highlights(&mut self) {
        if self.highlights.is_empty() || self.later.is_empty() {
            return;
        }
        let rounds = self.rounds();
        let mut displaced = AddrSet::default();
        let mut scheduled = Vec::new();
        for run in &self.highlights {
            run.schedule(&rounds, &mut displaced, &mut scheduled);
        }
        self.later
            .retain(|r| r.closer.is_none() || !displaced.contains(&(id(r.place.0), r.place.1)));
        self.later.extend(scheduled);
    }
}
