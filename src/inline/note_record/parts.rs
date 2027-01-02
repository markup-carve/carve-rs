//! C2-I-089 with C2-I-118: what the record of the notes tells parts that may end in a note, and a walk
//! inside one.
use super::detail::BracketDetail;
use super::{BracketReading, InFront, NoteRecord, Row};
use std::rc::Rc;

/// What is open at a place of a pass.
#[derive(Clone, Copy, Default)]
pub(in crate::inline) struct OpenAt {
    pub(in crate::inline) at: usize,
    /// The open brackets, and those of them above the last note in question.
    pub(in crate::inline) depth: usize,
    pub(in crate::inline) above: usize,
    /// How many more entries may be open.
    pub(in crate::inline) room: usize,
}

impl BracketReading {
    /// The entries besides brackets that may take room behind it.
    const fn other_entries(&self) -> usize {
        self.delimiters + self.refused
    }

    /// Whether nothing but brackets takes room in it, and each extension found some.
    const fn is_plain(&self) -> bool {
        self.other_entries() == 0 && !self.refused_extension
    }

    fn starts_line(&self, at: usize) -> Option<&BracketDetail> {
        let detail = self.detail.as_deref()?;
        (at >= self.holds_from.get() && detail.starts_line(at)).then_some(detail)
    }

    /// Whether the text reads on alike from `at`: a bracket stands there or a line starts there.
    fn meets(&self, at: usize) -> bool {
        self.holds(at).is_some() || self.starts_line(at).is_some()
    }

    fn keeps_tails(&self, at: usize) -> bool {
        self.detail.as_ref().is_some_and(|detail| detail.keeps_tails(at))
    }

    fn rows_before(&self, at: usize) -> usize {
        self.rows.partition_point(|row| row.at < at)
    }

    /// How many brackets were open at `at`, where an opener without room is text (C2-I-118).
    fn depth_at(&self, at: usize) -> usize {
        let Some(detail) = &self.detail else {
            return 0;
        };
        match &self.rest {
            Some((rest, number, joint)) if at > *joint => {
                detail.depth_in_rest(&rest.rows, *number, rest.rows_before(at))
            }
            _ => detail.depth_behind(self.rows_before(at)),
        }
    }

    /// The reading that tells what stands at `at`, this one or the one that it goes on like.
    fn teller(&self, at: usize) -> Option<&Self> {
        match &self.rest {
            Some((rest, _, joint)) if at >= *joint => {
                (rest.holds_from.get() <= *joint && rest.holds(at).is_some()).then_some(rest)
            }
            _ => self.holds(at).map(|_| self),
        }
    }

    /// Whether the last `above` brackets and one more are enough for all that close from `at` on, with
    /// `room` for more.
    fn falls_within(&self, at: usize, above: usize, room: usize) -> bool {
        let number = self.rows_before(at);
        let (below, fall) = self.rows.get(number).map_or_else(
            || (self.end.below, self.end.fall),
            |row: &Row| (row.course.below, row.course.fall),
        );
        // In front of a bracket the depth may only have fallen by then.
        let fall = if self.number(at).is_some() { fall } else { fall.max(below) };
        !self.refused_extension && below <= above && fall + self.other_entries() < room
    }
}

/// The readings of the notes of a content that is read in parts.
impl NoteRecord {
    pub(in crate::inline) fn with_detail(cap: usize) -> Self {
        Self { detail_cap: Some(cap), ..Self::default() }
    }

    pub(in crate::inline) const fn has_detail(&self) -> bool {
        self.detail_cap.is_some()
    }

    /// The text behind `at` reads as it did, so what earlier reads recorded holds there.
    pub(in crate::inline) fn hold_behind(&self, at: Option<usize>) {
        let Some(at) = at else {
            return;
        };
        let readings = self.whole.iter().chain(&self.joined).map(Rc::as_ref);
        for reading in readings.chain(&self.opened) {
            reading.holds_from.set(reading.holds_from.get().max(at + 1));
        }
    }

    /// Forgets what the passes of other reads recorded.
    pub(in crate::inline) fn forget(&mut self) {
        *self = Self { detail_cap: self.detail_cap, ..Self::default() };
    }

    /// A pass in which every caret pair opens came to the end of the content `text`.
    pub(in crate::inline) fn finish_opened(&mut self, mut reading: BracketReading, text: &str, peak: usize) {
        if let Some(detail) = reading.detail() {
            detail.peak = peak;
        }
        reading.end_with_content(text);
        self.opened = Some(reading);
    }

    /// Whether the notes that are open at the line start `open.at` stay open where every caret pair
    /// opens.
    pub(in crate::inline) fn stays_opened(&self, open: &OpenAt) -> bool {
        self.opened.as_ref().is_some_and(|opened| {
            let room = open.room.saturating_sub(opened.other_entries());
            !opened.refused_extension
                && (open.above == 0 || opened.keeps_tails(open.at))
                && opened.starts_line(open.at).is_some_and(|line| line.line_stays_open(open.at, room, open.above))
        })
    }

    /// Whether the note at `start` stays open with `room` for more entries, itself included, whatever
    /// becomes of each `%%` behind it.
    pub(in crate::inline) fn stays_text(&self, start: usize, room: usize) -> bool {
        let Some(reading) = self.reading(start).filter(|reading| !reading.refused_extension) else {
            return false;
        };
        let room = room.saturating_sub(1 + reading.other_entries());
        let number = reading.number(start + 1);
        number.zip(reading.detail.as_ref()).is_some_and(|(number, detail)| detail.bracket_stays_open(number, room))
    }

    /// Keeps the readings that tell of the `notes` in front of the note at `note` that they stay open.
    /// Returns whether there is one for each.
    pub(in crate::inline) fn keep_in_front(&mut self, notes: &[usize], note: usize) -> bool {
        self.in_front.clear();
        for &start in notes {
            let Some(reading) = self.reading(start).map(Rc::clone) else {
                return false;
            };
            let outside = reading.depth_at(start + 2);
            let depth = reading.depth_at(note) + 1;
            let room = reading.detail.as_ref().map_or(0, |detail| detail.origin.room);
            let (Some(above), Some(room)) = (depth.checked_sub(outside), room.checked_sub(outside)) else {
                return false;
            };
            // The last note has the fewest brackets above it.
            self.in_front.retain(|(other, _)| !Rc::ptr_eq(other, &reading));
            self.in_front.push((reading, InFront { depth, above, room }));
        }
        true
    }

    /// Whether the notes in front stay open where the closer at `at` is now the one of the note that
    /// `keep_in_front` was given.
    pub(in crate::inline) fn in_front_stay_open(&self, at: usize) -> bool {
        self.in_front.iter().all(|(reading, open)| {
            reading.teller(at).is_some_and(|teller| {
                reading.is_plain() && open.depth >= reading.depth_at(at) || teller.falls_within(at, open.above, open.room)
            })
        })
    }

    /// The last pass with every caret pair open, where it tells what stands from `at` on.
    fn opened_at(&self, at: usize) -> Option<&BracketReading> {
        self.opened.as_ref().filter(|opened| opened.meets(at) && opened.keeps_tails(at))
    }

    /// Whether that pass had as many brackets open there, and nothing but brackets counts.
    pub(in crate::inline) fn opened_stands_at(&self, open: &OpenAt) -> bool {
        self.opened_at(open.at).is_some_and(|opened| opened.is_plain() && opened.depth_at(open.at) == open.depth)
    }

    /// Whether the notes behind it open and close as in that pass.
    pub(in crate::inline) fn opened_reads_on(&self, open: &OpenAt) -> bool {
        let cap = self.detail_cap.unwrap_or_default();
        let opened = self.opened_at(open.at).and_then(|opened| opened.starts_line(open.at));
        opened.is_some_and(|opened| opened.had_room(open.at, open.depth, open.room, cap))
    }

    pub(in crate::inline) fn opened_meets(&self, at: usize) -> bool {
        self.opened.as_ref().is_some_and(|opened| opened.meets(at))
    }

    /// Whether the notes that the pass left open stay so.
    pub(in crate::inline) fn opened_stays(&self, open: &OpenAt) -> bool {
        self.opened_at(open.at).is_some_and(|opened| {
            opened.is_plain() && open.depth >= opened.depth_at(open.at)
                || opened.falls_within(open.at, open.above, open.room)
        })
    }
}
