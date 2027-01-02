//! C2-I-074 with C2-I-089: a second reading of a content, for one that `passes.rs` settled by a guess.
//! It goes in parts that may end inside notes which never close. It takes no guess: where a bound is
//! met, or a last read of the whole content does not confirm the parts, nothing is settled.
use super::Env;
use super::content::Content;
use super::note_passes::{Notes, OwnReads};
use super::note_record::{NoteRecord, OpenAt};
use super::scan::{Bufs, Goal, MAX_PASSES, Mark, PassEnd, Scanner, Site};
use crate::Arena;
use crate::hash::{AddrMap, AddrSet};
use aside::NoteAside;
use walk::NoteWalk;

mod aside;
mod budget;
mod entries;
mod images;
mod lines;
mod seen;
mod signs;
mod walk;

#[cfg(test)]
mod tests;

pub(super) use entries::{Entry, Role, Words};
pub(super) use images::PartImages;
pub(super) use lines::{FirstLines, LineStart};
pub(super) use signs::PassSigns;

/// The passes may read each byte of a part this often. What a part takes beyond that comes out of an
/// allowance of the content: this many bytes, and this many times its length.
const READS_OF_PART: usize = 64;
const FREE_AHEAD: usize = 1 << 14;
const READS_AHEAD: usize = 8;
/// So many parts may be tried once more in vain.
const VAIN_RETRIES: usize = 8;
/// So often the first pass of a part reads on to where a later one ended.
const LONGER_READS: usize = 4;

/// The notes that a pass opened, with the offset behind each that closed.
type NoteEnds = AddrMap<usize, Option<usize>>;

/// The `%%` of a content that are comments, or `None` where telling them takes a guess.
pub(super) fn settle(c: &Content<'_, '_>, env: &Env<'_, '_>, bufs: &mut Bufs) -> Option<AddrSet<usize>> {
    let mut reader = PartReader {
        c,
        env,
        bufs,
        images: PartImages::new(&c.text, env.depth_cap),
        notes: Notes::in_part(None, NoteRecord::with_detail(env.depth_cap), OwnReads::new(c.text.len())),
        pass_notes: Vec::new(),
        last: Mark::default(),
        first: FirstMark::default(),
        first_lines: FirstLines::default(),
        went_on: false,
        ended_in: Vec::new(),
        retries: VAIN_RETRIES,
        aside: NoteAside::default(),
        read: 0,
        walked: 0,
    };
    let is_settled = reader.read_parts() && reader.confirms();
    #[cfg(test)]
    super::passes::modes::count_read(reader.read);
    is_settled.then(|| reader.images.into_comments())
}

/// How a first pass stands, in which every caret pair opens.
#[derive(Default)]
struct FirstMark {
    mark: Mark,
    open: OpenAt,
    /// The last `%%` that it met and that is not settled.
    met: Option<usize>,
}

/// The place behind a part.
#[derive(Default)]
struct PartMark {
    /// How the last pass stood there.
    at: Mark,
    /// How the first one stood there or behind, where the later ones read the text in front in another
    /// way.
    first: Option<FirstMark>,
    /// The same for a pass on the side, as long as no part ended in a note.
    on_side: Option<Mark>,
}

struct PartReader<'r, 'e, 'a> {
    c: &'r Content<'e, 'a>,
    env: &'r Env<'e, 'a>,
    bufs: &'r mut Bufs,
    images: PartImages<'r>,
    /// What the last passes settled of the notes.
    notes: Notes,
    /// The notes of the last pass, and where it stood in the end.
    pass_notes: Vec<(usize, Option<usize>)>,
    last: Mark,
    first: FirstMark,
    /// The line starts of the first pass in the part.
    first_lines: FirstLines,
    /// Whether later passes followed the first one.
    went_on: bool,
    /// The notes that are text in front of the part, in source order.
    ended_in: Vec<usize>,
    retries: usize,
    aside: NoteAside,
    /// The bytes that all passes read, and those of them in walks inside notes.
    read: usize,
    walked: usize,
}

impl PartReader<'_, '_, '_> {
    const fn length(&self) -> usize {
        self.c.text.len()
    }

    // The passes.

    /// Runs one pass `from` a mark, as `drive` tells.
    fn scan<T>(
        &mut self,
        from: &Mark,
        notes: &mut Notes,
        drive: impl FnOnce(&mut Scanner<'_, '_, '_>) -> T,
    ) -> (PassEnd, T) {
        let arena = Arena::new();
        let site = Site { c: self.c, env: self.env, arena: &arena };
        let signs = self.images.start_pass();
        let own = notes.own;
        let mut scanner = Scanner::in_part(site, self.bufs, &self.images, signs, notes, from);
        let told = drive(&mut scanner);
        let mut end = scanner.finish();
        end.give_back(self.bufs);
        self.read += end.mark.at - from.at + own.spent_since(notes.own);
        let (read, signs) = (std::mem::take(&mut end.read), std::mem::take(&mut end.signs));
        let peak = read.peak;
        self.images.end_pass(read, signs);
        if let Some(opened) = end.opened.take() {
            notes.record.finish_opened(opened, &self.c.text, peak);
        }
        (end, told)
    }

    /// Runs a pass over the part and returns where it ended.
    fn pass(&mut self, from: &Mark, goal: Goal) -> (usize, super::note_passes::PassNotes) {
        let mut notes = std::mem::take(&mut self.notes);
        let (end, ()) = self.scan(from, &mut notes, |scanner| scanner.run_to(goal));
        self.notes = notes;
        // A note in front of the part tells of itself only once it closes.
        let opened = end.notes.read.iter().filter(|note| note.0 >= from.at || note.1.is_some());
        self.pass_notes = opened.copied().collect();
        self.last = end.mark;
        if let Some(lines) = end.lines {
            self.first_lines.go_on(from.at, lines);
        }
        (self.last.at, end.notes)
    }

    /// Starts passes that know nothing but `notes`.
    fn start_notes(&mut self, notes: Option<NoteEnds>) {
        let record = std::mem::take(&mut self.notes.record);
        self.notes = Notes::in_part(notes, record, self.notes.own);
    }

    // The notes of a part.

    /// Reads the part behind `mark`, at least to `goal`, and settles its notes. Returns where it ends,
    /// or `None` where they do not settle.
    fn read_notes(&mut self, mark: &PartMark, goal: usize, again: bool) -> Option<usize> {
        let holds_behind = self.images.start_read(again);
        self.notes.record.hold_behind(holds_behind);
        self.start_notes(None);
        // The later passes may stand in an image that the first one closed, and the other way round,
        // from the start of the part on.
        if mark.first.is_some() {
            self.images.caret_in_note(mark.at.at.saturating_sub(1));
        }
        let at = goal.max(mark.at.at + 1);
        let (end, found) = match &mark.first {
            None => self.pass(&mark.at, Goal { at, most_notes: None }),
            Some(first) => self.pass(&first.mark, Goal { at, most_notes: Some(0) }),
        };
        self.went_on = mark.first.is_some() || found.caret_in_note;
        if !self.went_on {
            return Some(self.finish_notes(end));
        }
        self.settle_notes(mark, end)
    }

    /// Runs the later passes behind a first one that ended at `end`. That one goes on as far as they
    /// come, so that each reads what it would in the whole content.
    fn settle_notes(&mut self, mark: &PartMark, mut end: usize) -> Option<usize> {
        let mut notes = NoteEnds::default();
        self.keep_first(mark, &mut notes);
        for _ in 0..LONGER_READS {
            self.images.start_passes();
            let to = self.narrow_notes(mark, end, notes.clone())?;
            let first_at = self.first.mark.at;
            if to < first_at && self.first.met >= Some(to) {
                // The first pass met a `%%` behind that may yet be a comment.
                end = first_at;
                self.images.drop_passes();
                continue;
            }
            if to <= first_at && self.stays_as_read() && self.reads_on_alike(to) {
                return Some(self.finish_notes(to));
            }
            self.images.drop_passes();
            end = self.read_first_on(mark, to, &mut notes);
        }
        None
    }

    /// The later passes go by the notes that the first one read, and it may go on from here. A part
    /// ends in a note only as long as no comment behind lets the first pass close that note.
    fn keep_first(&mut self, mark: &PartMark, notes: &mut NoteEnds) {
        for &(start, end) in &self.pass_notes {
            notes.insert(start, end);
            if start < mark.at.at && end.is_some() && self.ended_in.binary_search(&start).is_ok() {
                self.images.has_stopped = true;
            }
        }
        self.first = FirstMark {
            mark: self.last.clone(),
            open: self.last.open(self.env.depth_cap),
            met: self.images.last_met(),
        };
    }

    /// The later passes ended at `to`: the first one goes on up to there, or where it stands there and
    /// a note that it left open is text, to where that note closes or is known to stay open. Returns
    /// how far the later ones have to come next.
    fn read_first_on(&mut self, mark: &PartMark, to: usize, notes: &mut NoteEnds) -> usize {
        let from = std::mem::take(&mut self.first.mark);
        let is_behind = to > from.at;
        let goal = if is_behind {
            Goal { at: to, most_notes: Some(usize::MAX) }
        } else {
            Goal { at: from.at + 1, most_notes: Some(0) }
        };
        self.start_notes(None);
        let (end, _) = self.pass(&from, goal);
        self.keep_first(mark, notes);
        if is_behind { to } else { end }
    }

    /// Runs the later passes from `notes` on until they stay, and returns their end.
    fn narrow_notes(&mut self, mark: &PartMark, goal: usize, notes: NoteEnds) -> Option<usize> {
        self.start_notes(Some(notes));
        let mut end = goal;
        let mut passes = 0;
        let mut is_nested = false;
        while passes < MAX_PASSES + usize::from(is_nested) {
            let (to, mut found) = self.pass(&mark.at, Goal { at: end, most_notes: None });
            end = to;
            is_nested = found.nested;
            if !self.notes.narrow(&mut found, &self.c.text) {
                return Some(end);
            }
            passes += 1;
        }
        None
    }

    /// Whether each note that is text and that the first pass still leaves open stays open in it: else
    /// it spans what it closes over.
    fn stays_as_read(&self) -> bool {
        let first = &self.first;
        first.mark.at == self.length()
            || !first.mark.notes().any(|note| self.notes.text_form(note).is_some())
            || self.notes.record.stays_opened(&first.open)
    }

    /// Whether the notes behind the part that ends at `to` are those of the earlier read which told
    /// that the images open there form nothing. Near the depth cap that depends on the first pass.
    fn reads_on_alike(&mut self, to: usize) -> bool {
        if to == self.length() || !self.images.is_last_undecided(to) {
            return true;
        }
        let here = if self.first.mark.at == to { Some(&self.first.open) } else { self.first_lines.line(to) };
        here.is_some_and(|open| self.images.has_told_notes(open))
    }

    fn finish_notes(&mut self, end: usize) -> usize {
        let last_span = self.notes.texts().rfind(|note| note.1.is_some()).map(|note| note.0);
        self.images.finish_notes(end, &self.first_lines, last_span);
        end
    }

    // The parts.

    /// Reads the part behind `mark`, at least to `goal`. A read that comes to the end of the content may
    /// tell that a note stays open, so that the part ends near its goal after all.
    fn read_part(&mut self, mark: &PartMark, goal: usize) -> Option<usize> {
        let length = self.length();
        let end = self.read_notes(mark, goal, false);
        if end.is_some_and(|end| end < length) {
            return end;
        }
        let whole = if end.is_none() { self.read_notes(mark, length, true)? } else { length };
        let has_texts = self.notes.texts().next().is_some();
        if goal >= length || !has_texts || self.retries == 0 || self.images.is_settled(whole) {
            return Some(whole);
        }
        let end = self.read_notes(mark, goal, true);
        if end.is_some_and(|end| end < length) {
            return end;
        }
        self.retries -= 1;
        end.or_else(|| self.read_notes(mark, length, true))
    }

    /// Reads the part behind `mark` until its `%%` are settled, and returns its end.
    fn settle_part(&mut self, mark: &PartMark, goal: usize) -> Option<usize> {
        loop {
            let end = self.read_part(mark, goal).filter(|_| !self.images.has_stopped)?;
            if self.settles_hidden(mark, end) {
                continue;
            }
            let settles = !self.images.has_stopped && self.images.settle_part(mark.at.at..end);
            if self.images.has_stopped {
                return None;
            }
            if !settles {
                return Some(end);
            }
            self.walk_note(mark);
        }
    }

    /// Settles the first `%%` that the passes of the part read in an atom and that stands in no image,
    /// where the pass in which the first open note is still open shows it as text.
    fn settles_hidden(&mut self, mark: &PartMark, end: usize) -> bool {
        let first_text = self.notes.texts().next().map(|note| note.0);
        let Some(note) = self.ended_in.first().copied().into_iter().chain(first_text).min() else {
            return false;
        };
        let unshown = self.images.unshown(mark.at.at.max(note + 1)..end);
        let Some(&last) = unshown.last() else {
            return false;
        };
        let shown = self.read_aside(mark, note, last);
        let hidden = unshown.into_iter().find(|at| shown.contains(at));
        hidden.is_some_and(|at| self.images.settle_hidden(at, mark.at.at..end))
    }

    /// Where the last read settled a `%%` inside a note that closes, settles more of them in there.
    fn walk_note(&mut self, mark: &PartMark) {
        if self.notes.is_first_pass() {
            return;
        }
        let Some(at) = self.images.last_settled() else {
            return;
        };
        let around = self.pass_notes.iter().find(|note| note.0 < at && note.1 > Some(at));
        if let Some(&(note, Some(end))) = around {
            let from = self.read;
            NoteWalk::new(self, note, end - 1).walk(mark);
            self.walked += self.read - from;
        }
    }

    /// The part ended at `mark`. What is settled behind may close one of its notes that are text.
    fn end_part(&mut self, mark: &mut PartMark) {
        mark.at = std::mem::take(&mut self.last);
        self.images.end_part(mark.at.at);
        self.first_lines.drop_before(mark.at.at);
        mark.first = self.went_on.then(|| std::mem::take(&mut self.first));
        let is_known = mark.at.at == self.length() || !self.ended_in.is_empty();
        self.ended_in.extend(self.notes.texts().map(|note| note.0));
        if is_known {
            return;
        }
        if self.ended_in.is_empty() {
            mark.on_side = Some(mark.at.clone());
        } else {
            let closed = self.notes.candidates().map(std::mem::take).unwrap_or_default();
            self.aside = NoteAside::new(mark.on_side.take().unwrap_or_default(), closed);
        }
    }

    /// Reads the content in parts. Returns whether it came to the end.
    fn read_parts(&mut self) -> bool {
        let length = self.length();
        let mut ahead = FREE_AHEAD + READS_AHEAD * length;
        // A walk may settle `%%` far behind its part. The reads that took count for the text up to
        // there, once.
        let mut counted = 0;
        let mut mark = PartMark::default();
        while mark.at.at < length {
            let before = self.read - self.walked;
            let Some(end) = self.settle_part(&mark, 0) else {
                return false;
            };
            let reached = counted.max(end).max(self.images.settled_to().unwrap_or(0));
            self.end_part(&mut mark);
            let spent = (self.read - self.walked - before).saturating_sub(READS_OF_PART * (reached - counted));
            counted = reached;
            let Some(left) = ahead.checked_sub(spent) else {
                return false;
            };
            ahead = left;
        }
        true
    }

    /// Reads the content once more as a whole, as if nothing were known of its notes. Returns whether
    /// that leaves nothing to settle and each note that a part ended in is text: a `%%` that was settled
    /// behind one may close it after all, and then what the parts settled inside it does not hold.
    fn confirms(&mut self) -> bool {
        let length = self.length();
        let start = PartMark::default();
        self.images.start_part();
        self.images.forget_signs();
        self.notes.record.forget();
        self.read_part(&start, length).is_some()
            && !self.settles_hidden(&start, length)
            && !self.images.settle_part(0..length)
            && !self.images.has_stopped
            && !self.pass_notes.iter().any(|note| note.1.is_some() && self.ended_in.binary_search(&note.0).is_ok())
    }
}
