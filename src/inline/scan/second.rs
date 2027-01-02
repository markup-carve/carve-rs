//! The scan of a content in parts that may end in notes which stay open (C2-I-074, C2-I-089). Its
//! nodes are dropped: the passes only settle which `%%` are comments.
use super::super::note_passes::{Notes, PassNotes};
use super::super::note_record::{BracketReading, OpenAt, Origin};
use super::super::second::{Entry, FirstLines, LineStart, PartImages, PassSigns, Role, Words};
use super::{BKind, Bracket, Bufs, DepthMark, Mark, Scanner, Site};
use crate::inline::alt_images::AltRead;

/// From where on a pass may stop.
#[derive(Clone, Copy)]
pub(in crate::inline) struct Goal {
    pub(in crate::inline) at: usize,
    /// With at most so many notes open it stops there also where no part ends.
    pub(in crate::inline) most_notes: Option<usize>,
}

/// What a pass leaves.
pub(in crate::inline) struct PassEnd {
    pub(in crate::inline) mark: Mark,
    pub(in crate::inline) read: AltRead,
    pub(in crate::inline) signs: PassSigns,
    pub(in crate::inline) notes: PassNotes,
    /// The brackets of a pass that came to the end of the content with every caret pair open.
    pub(in crate::inline) opened: Option<BracketReading>,
    /// The line starts of such a pass.
    pub(in crate::inline) lines: Option<FirstLines>,
    bufs: PassBufs,
}

struct PassBufs {
    brackets: Vec<Bracket>,
    open_delims: Vec<DepthMark>,
    comments: Vec<(usize, usize)>,
}

impl PassEnd {
    /// Hands the buffers of the pass to the next one.
    pub(in crate::inline) fn give_back(&mut self, bufs: &mut Bufs) {
        bufs.brackets = std::mem::take(&mut self.bufs.brackets);
        bufs.open_delims = std::mem::take(&mut self.bufs.open_delims);
        bufs.comments = std::mem::take(&mut self.bufs.comments);
    }
}

impl<'r, 'e, 'a> Scanner<'r, 'e, 'a> {
    /// A scan that goes on `from` a mark.
    pub(in crate::inline) fn in_part(
        site: Site<'r, 'e, 'a>,
        bufs: &'r mut Bufs,
        images: &'r PartImages<'r>,
        mut signs: PassSigns,
        notes: &'r mut Notes,
        from: &Mark,
    ) -> Self {
        let mut comments = std::mem::take(&mut bufs.comments);
        comments.clear();
        let mut scanner = Self::new(site, Vec::new(), bufs, images.settled(), notes);
        scanner.comments = comments;
        scanner.start_at(from);
        signs.start(scanner.open_images);
        scanner.alts.signs = Some(Box::new(signs));
        scanner.part = Some(images);
        if scanner.notes.is_first_pass() {
            let (depth, room) = (scanner.brackets.len(), scanner.room());
            scanner.opened = Some(BracketReading::of_all(Origin { at: from.at, depth, room }));
        }
        scanner
    }

    /// Ends the pass.
    pub(in crate::inline) fn finish(mut self) -> PassEnd {
        let is_whole = self.i >= self.b.len();
        let mark = self.mark_here();
        self.pass_notes.reading = self.reading.take();
        let signs = self.alts.signs.take().map(|signs| *signs).unwrap_or_default();
        let Self { brackets, open_delims, comments, alts: read, pass_notes: notes, mut opened, .. } = self;
        let lines = opened.as_mut().and_then(BracketReading::detail).map(|detail| FirstLines::new(detail, read.peak));
        let bufs = PassBufs { brackets, open_delims, comments };
        PassEnd { mark, read, signs, notes, opened: opened.filter(|_| is_whole), lines, bufs }
    }

    /// Reads on until `stops` holds in front of a form or a text, or to the end of the content.
    pub(in crate::inline) fn run_until(&mut self, mut stops: impl FnMut(&mut Self) -> bool) {
        while self.i < self.b.len() && !stops(self) {
            self.advance();
        }
    }

    /// Reads on to the first end of a part at the goal or behind it, or to the end of the content.
    pub(in crate::inline) fn run_to(&mut self, goal: Goal) {
        while self.i < self.b.len() {
            if self.i >= goal.at && self.may_start_here() && self.ends_pass(goal.most_notes) {
                return;
            }
            self.advance();
            if self.i >= goal.at && self.is_behind_break() && self.stops_at_line() {
                return;
            }
        }
    }

    pub(in crate::inline) const fn place(&self) -> usize {
        self.i
    }

    pub(in crate::inline) const fn open_notes(&self) -> usize {
        self.notes_open
    }

    pub(in crate::inline) const fn holds_open_image(&self) -> bool {
        self.open_images > 0
    }

    pub(in crate::inline) const fn read_so_far(&self) -> &AltRead {
        &self.alts
    }

    /// The offset behind the note at `start`, once it closed in this pass.
    pub(in crate::inline) fn note_end(&self, start: usize) -> Option<usize> {
        self.pass_notes.read.iter().find(|note| note.0 == start).and_then(|note| note.1)
    }

    /// See `NoteRecord::opened_meets`.
    pub(in crate::inline) fn opened_meets(&self, at: usize) -> bool {
        self.notes.record.opened_meets(at)
    }

    pub(in crate::inline) fn is_behind_break(&self) -> bool {
        self.i.checked_sub(1).and_then(|last| self.at(last)) == Some(b'\n')
    }

    /// Whether a pass may start here: nothing that it reads looks back at a form in front.
    pub(in crate::inline) fn may_start_here(&self) -> bool {
        !matches!(self.i.checked_sub(1).and_then(|last| self.at(last)), Some(b'}' | b':'))
    }

    pub(in crate::inline) fn room(&self) -> usize {
        self.env.depth_cap.saturating_sub(self.depth())
    }

    /// The pass starts in a note in which each caret pair is an ordinary bracket.
    pub(in crate::inline) fn close_carets(&mut self) {
        if self.notes_open > 0 {
            self.reading = Some(BracketReading::new(self.i, self.open_delims.len()));
        }
    }

    /// Each `%%` that may stand in an image is text in this pass.
    pub(in crate::inline) const fn keep_all_percents(&mut self) {
        self.alts.caret_in_note = Some(0);
    }

    /// Whether no image around the note at `note` forms behind the last line start, as far as an
    /// earlier pass tells.
    pub(in crate::inline) fn outer_stay_open(&self, note: usize) -> bool {
        let signs = self.part.zip(self.alts.signs.as_deref());
        signs.is_some_and(|(part, signs)| part.outer_stay_open(note, &self.alts, signs))
    }

    /// Asks the part with what this pass tells so far.
    fn ask<T: Default>(&mut self, ask: impl FnOnce(&PartImages<'_>, &AltRead, &mut PassSigns) -> T) -> T {
        let Some((part, mut signs)) = self.part.zip(self.alts.signs.take()) else {
            return T::default();
        };
        let answer = ask(part, &self.alts, &mut signs);
        self.alts.signs = Some(signs);
        answer
    }

    fn ends_pass(&mut self, most_notes: Option<usize>) -> bool {
        most_notes.is_some_and(|most| self.notes_open <= most) || self.ends_part_here()
    }

    /// Whether nothing behind this place changes how the text in front reads, and the part holds
    /// something that took or may take another read.
    fn ends_part_here(&mut self) -> bool {
        let at = self.i;
        if at < self.notes.hidden_to || !self.is_outside_notes() {
            return false;
        }
        let tells = !self.notes.is_first_pass() || self.pass_notes.caret_in_note;
        self.ask(|part, read, signs| {
            !part.is_undecided(at, read, signs) && (tells || part.has_signs(at, read, signs))
        })
    }

    /// Whether no note that may close is open, and no note that is text spans this place or may still
    /// close behind it.
    fn is_outside_notes(&self) -> bool {
        self.notes_open == 0 && !self.pass_notes.may_close && !self.notes.covers(self.i)
    }

    fn stops_at_line(&mut self) -> bool {
        self.i >= self.notes.hidden_to && (self.ends_in_images() || self.ends_in_notes())
    }

    /// Whether a part ends here with images open that an earlier read tells to leave a `%%` in front
    /// out.
    fn ends_in_images(&mut self) -> bool {
        let at = self.i;
        self.is_outside_notes()
            && self.ask(|part, read, signs| part.is_undecided(at, read, signs) && part.stays_loose(at, read, signs))
    }

    /// Whether the first pass may stop here in an open note: an earlier read tells that it stays open,
    /// or it holds a caret pair, so that the next pass reads it anew.
    fn ends_in_notes(&mut self) -> bool {
        if !self.notes.is_first_pass() || self.notes_open == 0 {
            return false;
        }
        let open = OpenAt { at: self.i, depth: self.brackets.len(), above: 0, room: self.room() };
        self.pass_notes.caret_in_note |= self.notes.record.stays_opened(&open);
        self.pass_notes.caret_in_note
    }
}

/// What the scan tells of its brackets and its `%%`.
impl Scanner<'_, '_, '_> {
    /// What the brackets are recorded in: the reading of the open note, or that of the whole pass.
    pub(super) const fn recorder(&mut self) -> Option<&mut BracketReading> {
        if self.reading.is_some() { self.reading.as_mut() } else { self.opened.as_mut() }
    }

    pub(super) fn record_percent(&mut self, at: usize) {
        if let Some(detail) = self.recorder().and_then(BracketReading::detail) {
            detail.keep_percent(at);
        }
    }

    pub(super) fn open_image(&mut self, start: usize) {
        self.open_images += 1;
        if let Some(signs) = &mut self.alts.signs {
            signs.open_image(start);
        }
    }

    pub(super) fn close_image(&mut self) {
        self.open_images -= 1;
        if let Some(signs) = &mut self.alts.signs {
            signs.close_image();
        }
    }

    /// The closer at `at` closed the bracket that opened at `start`.
    pub(super) fn close_recorded(&mut self, at: usize, start: usize) {
        let (text, place) = (self.t, self.brackets.len());
        if let Some(reading) = self.recorder() {
            reading.close(at, place);
            if let Some(detail) = reading.detail() {
                detail.close(text, at, Some(start));
            }
        }
        let left = place.saturating_sub(self.text_notes_open);
        if let Some(signs) = &mut self.alts.signs {
            signs.close(Some(left));
        }
    }

    /// The closer here closes no bracket.
    pub(super) fn close_nothing(&mut self) {
        let (text, at) = (self.t, self.i);
        if let Some(reading) = self.recorder() {
            reading.close_nothing(at);
            if let Some(detail) = reading.detail() {
                detail.close(text, at, None);
            }
        }
        if let Some(signs) = &mut self.alts.signs {
            signs.close(None);
        }
    }

    pub(super) fn keeps_in_part(&mut self, part: &PartImages<'_>, at: usize) -> bool {
        let in_image = self.open_images > 0;
        let keeps = self.ask(|part, read, signs| part.keeps(at, in_image, read, signs));
        if keeps || part.settled().is_comment(at) {
            return keeps;
        }
        if let Some(signs) = &mut self.alts.signs {
            signs.pass_over(at);
        }
        if !self.alts.lines.is_empty() && self.hides_brackets(at) {
            self.alts.lines.forget();
        }
        false
    }

    /// A line starts here.
    pub(super) fn start_line(&mut self) {
        let (at, depth, room) = (self.i, self.brackets.len(), self.room());
        if let Some(detail) = self.recorder().and_then(BracketReading::detail) {
            detail.start_line(at, depth, room);
        }
        if self.notes_open > 0 || self.notes.covers(at) {
            return;
        }
        if let Some(mut signs) = self.alts.signs.take() {
            let line = self.line_start(&mut signs, room);
            signs.start_line(line, self.alts.last_cut);
            self.alts.signs = Some(signs);
        }
    }

    /// The entries that are open here.
    fn line_start(&self, signs: &mut PassSigns, room: usize) -> LineStart {
        let table = signs.entries();
        table.start();
        let mut from = 0;
        let mut brackets = 0;
        let mut below_images = None;
        for bracket in &self.brackets {
            let level = self.open_delims.get(from..bracket.delim_base).unwrap_or_default();
            from = bracket.delim_base;
            for delim in level {
                table.add(delimiter(delim));
            }
            let role = role(bracket);
            if matches!(role, Role::Image(_)) {
                below_images.get_or_insert(brackets);
            }
            brackets += usize::from(role != Role::TextNote);
            table.add(Entry { role, words: words(level, bracket.last_star, bracket.last_slash) });
        }
        let level = self.open_delims.get(from..).unwrap_or_default();
        for delim in level {
            table.add(delimiter(delim));
        }
        LineStart {
            at: self.i,
            brackets,
            below_images,
            room,
            stack: table.finish(),
            words: words(level, self.last_star, self.last_slash),
        }
    }
}

fn delimiter(delim: &DepthMark) -> Entry {
    Entry { role: Role::Delimiter { mark: delim.mark, braced: delim.braced }, words: Words::default() }
}

const fn role(bracket: &Bracket) -> Role {
    match bracket.kind {
        BKind::Plain => Role::Plain(bracket.start),
        BKind::Image { .. } => Role::Image(bracket.start),
        BKind::Footnote { .. } => Role::Footnote(bracket.start),
        BKind::Ext => Role::Extension(bracket.start),
        BKind::TextNote => Role::TextNote,
    }
}

/// Where the last marks between words stand among the delimiters of a level.
fn words(level: &[DepthMark], star: Option<usize>, slash: Option<usize>) -> Words {
    let place = |at: usize| level.partition_point(|delim| delim.at < at);
    Words { star: star.map(place), slash: slash.map(place) }
}
