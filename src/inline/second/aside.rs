//! C2-I-074 with C2-I-089: a read of the whole content that knows no note keeps the first open one open,
//! and each caret pair behind it is an ordinary bracket then. The reads in parts know that note and
//! skip this pass, so it is made here on the side where a `%%` may show only in it.
use super::{NoteEnds, PartMark, PartReader};
use crate::Arena;
use crate::hash::AddrSet;
use crate::inline::note_passes::{Notes, OwnReads};
use crate::inline::note_record::NoteRecord;
use crate::inline::scan::{Mark, Scanner, Site};
use crate::inline::second::PassSigns;

/// Once a part ended in the note: where the pass goes on, and the notes that close in front of it.
///
/// A part starts between two forms of the passes, but this one may be in the middle of a form there: a
/// bracket in front that closes no note in it may take a label. So it has a place of its own.
#[derive(Default)]
pub(super) struct NoteAside {
    mark: Mark,
    closed: NoteEnds,
}

impl NoteAside {
    pub(super) const fn new(mark: Mark, closed: NoteEnds) -> Self {
        Self { mark, closed }
    }
}

impl PartReader<'_, '_, '_> {
    /// Reads up to `to` with the note at `note` open, which stands in the part behind `mark` or in
    /// front of it, and returns the `%%` of the part that are text then.
    pub(super) fn read_aside(&mut self, mark: &PartMark, note: usize, to: usize) -> AddrSet<usize> {
        let goes_on = note < mark.at.at;
        // A copy of the notes for each read would cost the square of the length.
        let mut closed = if goes_on {
            std::mem::take(&mut self.aside.closed)
        } else {
            self.notes.candidates().map(std::mem::take).unwrap_or_default()
        };
        let is_added = !closed.contains_key(&note);
        if is_added {
            closed.insert(note, None);
        }
        let mut notes = Notes::in_part(Some(closed), NoteRecord::default(), OwnReads::default());
        if goes_on {
            self.move_aside(&mut notes, mark.at.at);
        }
        let from = if goes_on { self.aside.mark.clone() } else { mark.on_side.clone().unwrap_or_default() };
        let shown = self.scan_aside(&mut notes, &from, |scanner| {
            scanner.run_until(|scanner| scanner.place() > to);
            scanner.read_so_far().kept_signs().into_iter().collect()
        });
        let mut closed = notes.candidates().map(std::mem::take).unwrap_or_default();
        if is_added {
            closed.remove(&note);
        }
        if goes_on {
            self.aside.closed = closed;
        } else if let Some(candidates) = self.notes.candidates() {
            *candidates = closed;
        }
        shown
    }

    /// Moves the mark up to the last place in front of the part at `start` where the pass is between two
    /// forms.
    fn move_aside(&mut self, notes: &mut Notes, start: usize) {
        let from = std::mem::take(&mut self.aside.mark);
        let last = self.scan_aside(notes, &from, |scanner| {
            let mut last = from.at;
            scanner.run_until(|scanner| {
                if scanner.place() <= start && scanner.may_start_here() {
                    last = scanner.place();
                }
                scanner.place() >= start
            });
            last
        });
        self.aside.mark = if last == from.at {
            from
        } else {
            self.scan_aside(notes, &from, |scanner| {
                scanner.run_until(|scanner| scanner.place() >= last);
                scanner.mark_here()
            })
        };
    }

    fn scan_aside<T>(
        &mut self,
        notes: &mut Notes,
        from: &Mark,
        drive: impl FnOnce(&mut Scanner<'_, '_, '_>) -> T,
    ) -> T {
        let arena = Arena::new();
        let site = Site { c: self.c, env: self.env, arena: &arena };
        let mut scanner = Scanner::in_part(site, self.bufs, &self.images, PassSigns::default(), notes, from);
        scanner.keep_all_percents();
        scanner.close_carets();
        let told = drive(&mut scanner);
        let mut end = scanner.finish();
        end.give_back(self.bufs);
        self.read += end.mark.at - from.at;
        told
    }
}
