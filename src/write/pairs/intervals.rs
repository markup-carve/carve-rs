//! Compose each interval for an empty scanner, a valid pending
//! opener, and a pending opener that can only consume its closer.
//! A report is sticky so collection can skip all unchanged spans.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Effect {
    Empty,
    Carry,
    Blocked,
    Open(usize),
    Report,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Interval {
    pub empty: Effect,
    pub pending: Effect,
    pub blocked: Effect,
}

impl Interval {
    pub(super) const INACTIVE: Self = Self {
        empty: Effect::Empty,
        pending: Effect::Carry,
        blocked: Effect::Blocked,
    };

    fn advance(self, incoming: Effect) -> Effect {
        match incoming {
            Effect::Report => Effect::Report,
            Effect::Empty => self.empty,
            Effect::Blocked => self.blocked,
            _ if self.pending == Effect::Carry => incoming,
            _ => self.pending,
        }
    }

    fn then(self, right: Self) -> Self {
        Self {
            empty: right.advance(self.empty),
            pending: right.advance(self.pending),
            blocked: right.advance(self.blocked),
        }
    }
}

pub(super) struct Scan {
    base: usize,
    intervals: Vec<Interval>,
}

impl Scan {
    pub(super) fn new(count: usize) -> Self {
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

    pub(super) fn set(&mut self, slot: usize, mut interval: Interval) {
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

    // A blocked opener consumes the same closer as a reporting one,
    // leaving the same state after the rest of that delimiter run.
    pub(super) fn collect(
        &self,
        index: usize,
        incoming: Effect,
        pairs: &mut Vec<(usize, usize)>,
    ) -> Effect {
        let effect = self.at(index).advance(incoming);
        if effect != Effect::Report {
            return effect;
        }
        if index >= self.base {
            if let Effect::Open(slot) = incoming {
                pairs.push((slot, index - self.base));
            }
            return self.at(index).blocked;
        }
        let left = self.collect(index * 2, incoming, pairs);
        self.collect(index * 2 + 1, left, pairs)
    }
}
