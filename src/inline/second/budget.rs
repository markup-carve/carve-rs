//! How often a part of a content may be read.

/// A part may be read this often, or as often as the free bytes allow, so the cost stays linear in a
/// document of many contents.
const EXACT_READS: usize = 8;
const FREE_BYTES: usize = 1 << 14;
/// So many runs of comments may end early in a part without counting towards the bound on its reads.
/// More of them count, and end early only while that many more reads are left for the others.
const SHORT_RUNS: usize = 12;
const READS_KEPT: usize = 3;

/// The reads of a part that count, and its runs of comments that ended early.
#[derive(Default)]
pub(super) struct ReadBound {
    reads: usize,
    spent: usize,
    short_runs: usize,
}

impl ReadBound {
    pub(super) const fn add(&mut self, charge: usize) {
        self.reads += 1;
        self.spent += charge;
    }

    /// Whether fewer than `more` reads that count `charge` may follow the next one.
    const fn leaves_less(&self, charge: usize, more: usize) -> bool {
        self.reads + more >= EXACT_READS && self.spent + (1 + more) * charge > FREE_BYTES
    }

    pub(super) const fn is_last(&self, charge: usize) -> bool {
        self.leaves_less(charge, 1)
    }

    /// Whether another run may end early.
    pub(super) const fn may_end_early(&self, charge: usize) -> bool {
        self.short_runs < SHORT_RUNS || !self.leaves_less(charge, 1 + READS_KEPT)
    }

    /// A run ended early. Returns whether that costs nothing.
    pub(super) const fn end_early(&mut self) -> bool {
        self.short_runs += 1;
        self.short_runs <= SHORT_RUNS
    }
}
