//! C2-W-088: the bulk candidate that failed, for a reported-openers-only candidate that turns out to be the same one.

use super::super::compare::count_read;
use super::super::repair::SavedGroup;
use super::StageB;

pub(super) struct FailedBulk<'t> {
    candidate: SavedGroup<'t>,
    /// The writes of the group so far. A later one leaves another parse behind.
    writes: usize,
    losses: usize,
    /// The work of its write and of all before it.
    work: usize,
}

impl<'t> StageB<'_, 't, '_> {
    /// The bulk candidate as written, before its comparison.
    pub(super) fn bulk_candidate(&self) -> FailedBulk<'t> {
        FailedBulk {
            candidate: SavedGroup::new(self.w, self.group),
            writes: self.writes,
            losses: self.w.sp.losses.len(),
            work: self.w.work_chars,
        }
    }

    /// Writes the group, or takes the lines of `bulk` where the group now asks for that candidate again. Its comparison
    /// then stands, and `round` still holds its parse. True for the lines of `bulk`.
    pub(super) fn write_unless_repeated(&mut self, bulk: Option<&FailedBulk<'t>>) -> bool {
        let Some(bulk) = bulk.filter(|bulk| self.is_again(bulk)) else {
            self.write();
            return false;
        };
        self.w.lines = bulk.candidate.lines().to_vec();
        true
    }

    /// The parse that a repeated candidate saves stays part of the work budget (C2-W-133).
    pub(super) fn charge_repeated(&mut self) {
        if let Some(source) = self.round.source {
            count_read(self.w, source);
        }
    }

    /// Whether the write of `bulk` took no work and its comparison only that of its parse, so that a repetition takes just
    /// the work that [`Self::charge_repeated`] counts.
    pub(super) fn took_one_parse(&self, bulk: &FailedBulk<'t>) -> bool {
        let parse = self.round.source.map_or(0, str::len);
        self.write_work == 0 && self.w.work_chars == bulk.work.saturating_add(parse)
    }

    /// Whether the group asks for `bulk`, with no write since.
    pub(super) fn is_again(&self, bulk: &FailedBulk<'t>) -> bool {
        self.writes == bulk.writes
            && self.w.sp.losses.len() == bulk.losses
            && bulk.candidate.is_asked_again(self.w)
    }
}
