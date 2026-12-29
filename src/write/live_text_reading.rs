//! A written source read back: what it gives that the tree does not hold, and the backslashes that take that back.

use super::copied::holds;
use super::places::{self, Finder, LinkMark};
use super::{Construct, Constructs, Expected, Range, ReadBack, Spot, Unwatched, marks, read};
use std::collections::BTreeSet;
use std::rc::Rc;

/// Each round reads the whole source once, so the cost stays linear.
const ROUNDS: usize = 8;

/// A source with the constructs it gives that the tree does not hold.
#[derive(Debug, Clone)]
pub(super) struct Reading {
    pub(super) source: String,
    live: Vec<Construct>,
    /// How many of them act on the page.
    active: usize,
    /// How many constructs of the tree it does not give.
    missing: usize,
    spots: Rc<[Spot]>,
    /// Where the sources stand that the writer copied. They take no backslash.
    copied: Rc<[Range]>,
}

impl Reading {
    pub(super) fn of(source: String, expected: &Expected) -> Option<Self> {
        let found = read(&source, &[], &mut Unwatched)?;
        Some(Self::with(source, found, expected))
    }

    /// [`Self::of`] with the parse that `read_back` keeps.
    pub(super) fn first(
        source: &str,
        expected: &Expected,
        read_back: &ReadBack<'_>,
    ) -> Option<Self> {
        let found = Constructs::of(read_back.of(source)?, None, &[], &mut Unwatched);
        Some(Self::with(source.to_string(), found, expected))
    }

    fn with(source: String, mut found: Constructs, expected: &Expected) -> Self {
        let spots = std::mem::take(&mut found.spots).into();
        let copied = (expected.copied)
            .mark(&mut found.found, &source, &expected.counts)
            .into();
        let (live, missing) = expected.compare(found, &source);
        let active = live.iter().filter(|c| c.active).count();
        Self {
            source,
            live,
            active,
            missing,
            spots,
            copied,
        }
    }

    fn is_safer_than(&self, other: &Self) -> bool {
        let rank = |r: &Self| (r.active, r.live.len(), r.missing);
        rank(self) < rank(other)
    }

    /// Where its constructs take a backslash.
    fn places(&self, expected: &Expected, only_active: bool, mark: LinkMark) -> BTreeSet<usize> {
        let mut finder = Finder::new(&self.source, mark, &expected.copied_tails);
        let chosen = self.live.iter().filter(|c| c.active || !only_active);
        chosen
            .flat_map(|c| finder.places(c, expected.count(&c.key)))
            .filter(|at| !holds(&self.copied, *at))
            .collect()
    }

    /// The reading with a backslash at the constructs that `chosen` takes, or `None` where none of them takes one.
    fn escaped(&self, expected: &Expected, only_active: bool, mark: LinkMark) -> Option<Self> {
        let places = self.places(expected, only_active, mark);
        Self::of(places::with_backslashes(&self.source, places)?, expected)
    }

    /// The reading with a backslash at each opener that a text holds in the paragraphs of its constructs: brackets that
    /// nest deeper than a parse reads only show once those above them are escaped. What the tree holds stays.
    fn blanket(&self, expected: &Expected) -> Option<Self> {
        let starts = self.live.iter().filter_map(|c| Some(c.range?.0)).collect();
        let live = self.live.iter().map(|c| c.place).collect();
        let mut places = marks::text_openers(&self.source, &self.spots, &live, starts);
        let own = self.places(expected, false, LinkMark::Open);
        // The `[` behind an escaped `^` could still open a footnote reference.
        let behind_caret = |at: usize| {
            let rest = self.source.as_bytes().get(at..).unwrap_or_default();
            at + usize::from(rest.starts_with(b"^["))
        };
        places.extend(own.into_iter().map(behind_caret));
        places.retain(|at| !holds(&self.copied, *at));
        Self::of(places::with_backslashes(&self.source, places)?, expected)
    }

    /// The safest of the ways to escape the reading.
    fn next(&self, expected: &Expected) -> Option<Self> {
        let marks: &[LinkMark] = if self.live.iter().any(|c| c.ty == "image") {
            &[LinkMark::Open, LinkMark::Close, LinkMark::Bang]
        } else {
            &[LinkMark::Open, LinkMark::Close]
        };
        let mut best: Option<Self> = None;
        for only_active in [false, true] {
            if only_active && self.active == self.live.len() {
                break;
            }
            for mark in marks {
                if let Some(next) = self.escaped(expected, only_active, *mark)
                    && best.as_ref().is_none_or(|best| next.is_safer_than(best))
                {
                    best = Some(next);
                }
            }
        }
        best
    }

    pub(super) fn repaired(self, expected: &Expected) -> Self {
        let best = self.repeated(|reading| reading.next(expected));
        best.repeated(|reading| reading.blanket(expected))
    }

    /// The safest of the readings that `next` gives one after the other. An escaped construct can uncover another one, so
    /// a round that gains nothing is followed by one more.
    fn repeated(self, next: impl Fn(&Self) -> Option<Self>) -> Self {
        let mut reading = self.clone();
        let mut best = self;
        let mut idle = 0;
        for _ in 0..ROUNDS {
            if idle == 2 || best.live.is_empty() {
                break;
            }
            let Some(next) = next(&reading) else {
                break;
            };
            idle += 1;
            if next.is_safer_than(&best) {
                best = next.clone();
                idle = 0;
            }
            reading = next;
        }
        best
    }
}
