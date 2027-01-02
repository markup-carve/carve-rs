//! C2-I-074 with C2-I-089: the `%%` inside a note that closes for now. One that becomes a comment may
//! take the closer of the note away, and then the note closes further out. Reading the whole part again
//! for each of them costs the square of its length, so they are settled from inside the note, in the
//! order in which the reads of the part would settle them.
use super::{NoteEnds, PartMark, PartReader};
use crate::inline::note_passes::{Notes, OwnReads, TextForm};
use crate::inline::note_record::OpenAt;
use crate::inline::scan::{Mark, PassEnd, Scanner};
use std::ops::Range;

/// The walk may read each byte that it passes this often, and so many bytes besides.
const READS_OF_WALK: usize = 48;
const FREE_IN_WALK: usize = 1 << 12;
/// A note is followed so far behind its last closer, and so many times its length up to there. One that
/// stays open would be read to the end of the content for nothing.
const FREE_BEHIND: usize = 1 << 9;
const LENGTHS_BEHIND: usize = 4;
/// The most notes in front that the walk checks at each step.
const MOST_IN_FRONT: usize = 16;

/// A pass beside the one in the note: where it starts next.
#[derive(Default)]
struct Trail {
    mark: Mark,
    next: Option<Mark>,
    /// The last place that the pass came to in front of the mark in the note: its next mark is made
    /// there.
    goal: Option<usize>,
}

impl Trail {
    /// The `%%` at `at` is settled next.
    fn advance(&mut self, at: usize) {
        if let Some(next) = self.next.take_if(|next| next.at <= at) {
            self.mark = next;
        }
    }

    /// Reads on until `stops` holds, with marks up to the place `base`.
    fn run(&mut self, scanner: &mut Scanner<'_, '_, '_>, base: usize, mut stops: impl FnMut(&Scanner<'_, '_, '_>) -> bool) {
        let goal = self.goal;
        let from = self.mark.at;
        self.next = None;
        scanner.run_until(|scanner| {
            if stops(scanner) {
                return true;
            }
            let at = scanner.place();
            if Some(at) == goal && at > from {
                self.next = Some(scanner.mark_here());
            }
            if at <= base && scanner.may_start_here() {
                self.goal = Some(at);
            }
            false
        });
    }
}

/// What a pass found of the note.
struct Inside {
    close: usize,
    images: Vec<Range<usize>>,
    kept: Vec<usize>,
    /// Whether the images around it stay open as far as the pass tells.
    outer_stay_open: bool,
}

pub(super) struct NoteWalk<'w, 'r, 'e, 'a> {
    reader: &'w mut PartReader<'r, 'e, 'a>,
    note: usize,
    /// Where the note closed last.
    closer: usize,
    /// Those of the notes in front that are text and never closed in the first pass.
    unclosed: Vec<usize>,
    /// Where the next pass inside the note starts, with no `%%` in front that is not settled, and the
    /// next such place.
    mark: Mark,
    next: Option<Mark>,
    /// The same for the first pass, in which every caret pair opens.
    first: Trail,
    /// Where the first pass does not open the note, it closes only if it does with its caret pairs open,
    /// as this pass tells, with the notes that it opened in the note.
    hidden: Option<Trail>,
    in_hidden: Vec<usize>,
    /// Whether images are open around the note, and then the line start behind it that the passes read
    /// on to.
    is_in_image: bool,
    behind: Option<usize>,
    /// The notes that the first pass opened behind the start of the note, in their order.
    opened: Vec<usize>,
}

impl<'w, 'r, 'e, 'a> NoteWalk<'w, 'r, 'e, 'a> {
    pub(super) fn new(reader: &'w mut PartReader<'r, 'e, 'a>, note: usize, closer: usize) -> Self {
        Self {
            reader,
            note,
            closer,
            unclosed: Vec::new(),
            mark: Mark::default(),
            next: None,
            first: Trail::default(),
            hidden: None,
            in_hidden: Vec::new(),
            is_in_image: false,
            behind: None,
            opened: Vec::new(),
        }
    }

    /// Settles `%%` inside the note as long as it closes and nothing in front of it depends on them. The
    /// part starts at `start`, and its last read settled a `%%` inside the note.
    pub(super) fn walk(mut self, start: &PartMark) {
        let from = self.reader.read;
        if !self.may_go_on(from) || !self.enter(start) {
            return;
        }
        while self.may_go_on(from) {
            let Some(at) = self.first_outside().filter(|&at| self.go_on(at)) else {
                return;
            };
            self.reader.images.settle_in_note(at);
        }
    }

    /// Whether the walk that started after so many bytes may read on, alone and with those before it.
    const fn may_go_on(&self, from: usize) -> bool {
        let read = self.reader.read - from;
        read <= FREE_IN_WALK + READS_OF_WALK * (self.closer - self.note)
            && self.reader.walked + read <= FREE_IN_WALK + READS_OF_WALK * self.reader.length()
    }

    /// Runs a pass by what the last read of the part settled about the notes.
    fn scan_settled<T>(&mut self, from: &Mark, drive: impl FnOnce(&mut Scanner<'_, '_, '_>) -> T) -> (PassEnd, T) {
        let mut notes = std::mem::take(&mut self.reader.notes);
        let told = self.reader.scan(from, &mut notes, drive);
        self.reader.notes = notes;
        told
    }

    /// Runs a pass that knows nothing of the notes but `known`.
    fn scan_by<T>(
        &mut self,
        known: Option<NoteEnds>,
        from: &Mark,
        drive: impl FnOnce(&mut Scanner<'_, '_, '_>) -> T,
    ) -> (PassEnd, T) {
        // Such a pass asks for no record, but it may leave one.
        let record = std::mem::take(&mut self.reader.notes.record);
        let mut notes = Notes::in_part(known, record, OwnReads::default());
        let told = self.reader.scan(from, &mut notes, drive);
        self.reader.notes.record = notes.record;
        told
    }

    /// Reads up to the note, in the first pass and in the last one. Returns whether the walk may start
    /// there.
    fn enter(&mut self, start: &PartMark) -> bool {
        let note = self.note;
        let part = start.at.at..note;
        let in_front: Vec<usize> = self.reader.notes.texts().map(|text| text.0).filter(|at| part.contains(at)).collect();
        let notes = &self.reader.notes;
        let never_closed = |at: &usize| matches!(notes.text_form(*at), Some(TextForm::Unclosed));
        self.unclosed = in_front.iter().copied().filter(never_closed).collect();
        if in_front.len() > MOST_IN_FRONT || !self.reader.notes.record.keep_in_front(&in_front, note) {
            return false;
        }
        let from = start.first.as_ref().map_or(&start.at, |first| &first.mark);
        if from.at > note {
            return false;
        }
        let (end, may_start) = self.scan_by(None, from, |scanner| {
            scanner.run_until(|scanner| scanner.place() >= note);
            (scanner.place() == note || scanner.may_start_here(), scanner.room() > 0)
        });
        let is_hidden = end.mark.at != note || !may_start.1;
        if !may_start.0 || self.hides_in_front(&part, &end.notes.read) {
            return false;
        }
        self.first.mark = end.mark;
        let (end, is_in_image) = self.scan_settled(&start.at, |scanner| {
            scanner.run_until(|scanner| scanner.place() >= note);
            let is_outside = scanner.place() == note && scanner.open_notes() == 0;
            // The next step opens the note.
            scanner.run_until(|scanner| scanner.place() > note);
            (is_outside && scanner.open_notes() == 1).then(|| scanner.holds_open_image())
        });
        let Some(is_in_image) = is_in_image else {
            return false;
        };
        self.is_in_image = is_in_image;
        self.hidden = is_hidden.then(|| Trail { mark: end.mark.clone(), ..Trail::default() });
        self.mark = end.mark;
        true
    }

    /// Whether a note in `part` closes that the first pass, which opened the notes `opened`, did not
    /// open. What is settled behind it may open it again.
    fn hides_in_front(&mut self, part: &Range<usize>, opened: &[(usize, Option<usize>)]) -> bool {
        let notes = &mut self.reader.notes;
        let closed: Vec<usize> = notes.candidates().into_iter().flat_map(|notes| notes.keys().copied()).collect();
        closed.into_iter().filter(|at| part.contains(at)).any(|at| {
            notes.text_form(at).is_none() && opened.binary_search_by_key(&at, |note| note.0).is_err()
        })
    }

    /// The first `%%` in the note that is to be settled, or `None` where there is none or the reading of
    /// the part may change.
    fn first_outside(&mut self) -> Option<usize> {
        if self.hidden.is_some() && !self.read_hidden() {
            return None;
        }
        let inside = self.read_note()?;
        self.closer = inside.close;
        if !self.reader.notes.record.in_front_stay_open(inside.close) || !inside.outer_stay_open {
            return None;
        }
        if !self.read_first(inside.close) || self.in_hidden.iter().any(|note| self.opened.binary_search(note).is_ok()) {
            return None;
        }
        let first = self.reader.images.first_outside(&inside.images, inside.close)?;
        // One that only a pass of another note shows changes how that note reads, which the records
        // here do not tell.
        inside.kept.contains(&first).then_some(first)
    }

    /// Reads the note from the mark on, and then on to the next line where images are open around it.
    /// `None` where it stays open or closes far behind.
    fn read_note(&mut self) -> Option<Inside> {
        let (note, text, is_in_image) = (self.note, &self.reader.c.text, self.is_in_image);
        let end = self.closer + FREE_BEHIND + LENGTHS_BEHIND * (self.closer - note);
        self.reader.images.start_read_in_note();
        self.reader.images.caret_in_note(note);
        let mark = std::mem::take(&mut self.mark);
        let mut next = None;
        let mut behind = None;
        let (_, inside) = self.scan_settled(&mark, |scanner| {
            scanner.close_carets();
            scanner.run_until(|scanner| {
                if scanner.place() > mark.at && scanner.is_behind_break() && scanner.read_so_far().loose.is_none() {
                    next = Some(scanner.mark_here());
                }
                scanner.open_notes() == 0 || scanner.place() >= end
            });
            let close = scanner.note_end(note)? - 1;
            let (images, kept) = (scanner.read_so_far().images().to_vec(), scanner.read_so_far().kept_signs());
            let rest = text.get(close + 1..).unwrap_or_default();
            let line = rest.find('\n').map_or(rest, |length| rest.get(..length).unwrap_or_default());
            let outer_stay_open = if !is_in_image {
                true
            } else if line.len() == rest.len() {
                !line.contains(']')
            } else if line.contains('^') {
                false
            } else {
                let to = close + line.len() + 2;
                scanner.run_until(|scanner| scanner.place() >= to);
                behind = Some(scanner.place());
                scanner.outer_stay_open(note)
            };
            Some(Inside { close, images, kept, outer_stay_open })
        });
        self.mark = mark;
        self.next = next;
        self.behind = behind;
        inside
    }

    /// Reads on in the pass in which every caret pair opens, until it is behind `close`. Returns whether
    /// the notes in front stay open there.
    fn read_first(&mut self, close: usize) -> bool {
        let base = self.next.as_ref().unwrap_or(&self.mark).at;
        let (behind, asks) = (self.behind, !self.unclosed.is_empty());
        let mut trail = std::mem::take(&mut self.first);
        let from = trail.mark.clone();
        let (end, ()) = self.scan_by(None, &from, |scanner| {
            trail.run(scanner, base, |scanner| {
                let at = scanner.place();
                behind.map_or_else(|| at > close && (!asks || scanner.opened_meets(at)), |behind| at >= behind)
            });
        });
        self.first = trail;
        self.opened.retain(|&note| note < from.at);
        self.opened.extend(end.notes.read.iter().map(|note| note.0).filter(|&note| note >= from.at));
        self.meets_behind(&end.mark) && self.opened_stay(&end)
    }

    /// Reads the note with its caret pairs open, as the scan does ahead of a pass for a note that the
    /// first one does not open. Returns whether it closes. A note inside it that the first pass opens
    /// would read in another way, so the walk ends where there is one.
    fn read_hidden(&mut self) -> bool {
        let Some(mut trail) = self.hidden.take() else {
            return true;
        };
        let (note, base, from) = (self.note, self.mark.at, trail.mark.clone());
        let (end, closes) = self.scan_by(Some(NoteEnds::default()), &from, |scanner| {
            trail.run(scanner, base, |scanner| scanner.open_notes() == 0);
            scanner.note_end(note).is_some()
        });
        self.hidden = Some(trail);
        self.in_hidden = end.notes.read.iter().map(|note| note.0).filter(|&at| at != note).collect();
        closes
    }

    /// Whether the first pass stands at the line start behind the note as the last one did there. Else
    /// the notes behind may read in another way, and then so may the images around the note.
    fn meets_behind(&self, mark: &Mark) -> bool {
        let Some(behind) = self.behind else {
            return true;
        };
        mark.at >= self.reader.length()
            || mark.at == behind
                && self.reader.notes.record.opened_stands_at(&mark.open(self.reader.env.depth_cap))
    }

    /// Whether the notes in front that never closed stay open behind the first pass.
    fn opened_stay(&self, end: &PassEnd) -> bool {
        let Some(&last) = self.unclosed.last() else {
            return true;
        };
        let closes = |note: &(usize, Option<usize>)| note.1.is_some() && self.unclosed.contains(&note.0);
        if end.notes.read.iter().any(closes) {
            return false;
        }
        let open = end.mark.open(self.reader.env.depth_cap);
        end.mark.at >= self.reader.length()
            || self.reader.notes.record.opened_stays(&OpenAt { above: end.mark.above(last), ..open })
    }

    /// The `%%` at `at` is settled next: the passes start behind what stands in front of it. Returns
    /// whether they can.
    fn go_on(&mut self, at: usize) -> bool {
        if at < self.mark.at || self.next.as_ref().is_some_and(|next| next.at > at) {
            return false;
        }
        if let Some(next) = self.next.take() {
            self.mark = next;
        }
        self.first.advance(at);
        if let Some(hidden) = &mut self.hidden {
            hidden.advance(at);
        }
        self.first.mark.at <= at
    }
}
