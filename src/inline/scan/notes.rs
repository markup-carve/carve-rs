//! Inline footnotes in the scan (C2-I-089).
use super::super::alt_images::AltRead;
use super::super::note_passes::TextForm;
use super::super::note_record::{Ahead, BracketReading, Origin};
use super::{BKind, Bufs, FORM_START, K, Kind, Node, Scanner, Site};

/// Whether a footnote reference starts at `at` whose brackets pair with each other too where the caret is
/// text.
fn is_plain_reference(text: &str, at: usize) -> bool {
    let label = text.get(at..).and_then(|rest| rest.strip_prefix("[^")).unwrap_or_default();
    let end = label.bytes().take_while(|byte| byte.is_ascii_alphanumeric() || b"_-".contains(byte)).count();
    let behind = label.as_bytes().get(end..).unwrap_or_default();
    end > 0 && behind.first() == Some(&b']') && !matches!(behind.get(1), Some(b'(' | b'[' | b'{'))
}

impl<'e, 'a> Scanner<'_, 'e, 'a> {
    /// A caret pair here opens nothing: it stands in a note that may close, or in the span of one
    /// that is text.
    pub(super) fn carets_ordinary(&self, i: usize) -> bool {
        self.reading.is_some() || self.notes.covers(i)
    }

    pub(super) fn open_caret(&mut self, i: usize) {
        self.last_caret = Some(i);
        if self.notes_open > 0 {
            self.pass_notes.caret_in_note = true;
            if self.part.is_none() || !is_plain_reference(self.t, i) {
                self.alts.caret_in_note.get_or_insert(i);
            }
        }
    }

    /// `^[`; that of a note that is text is text, both characters.
    pub(super) fn note_open(&mut self, i: usize) -> bool {
        self.settle_note(i);
        if self.carets_ordinary(i) {
            return false;
        }
        let form = self.notes.text_form(i);
        if form.is_some() && self.part.is_some() {
            self.pass_notes.may_close |= !self.notes.record.stays_text(i, self.room());
        }
        match form {
            Some(TextForm::Closed) => {
                self.flush();
                self.text_from = Some(i);
                self.i = i + 2;
                true
            }
            Some(TextForm::Unclosed) => self.push_bracket(i, i + 2, BKind::TextNote),
            None => {
                self.open_caret(i);
                let number = self.pass_notes.read.len();
                self.push_bracket(i, i + 2, BKind::Footnote { number })
            }
        }
    }

    /// The note at `start` was pushed.
    pub(super) fn start_note(&mut self, start: usize) {
        self.notes_open += 1;
        self.pass_notes.read.push((start, None));
        if self.notes.may_close(start) {
            let reading = BracketReading::new(start + 1, self.open_delims.len());
            self.reading = Some(if self.notes.record.has_detail() {
                let room = self.room().saturating_sub(1);
                reading.with_detail(Origin { at: start + 2, depth: 0, room })
            } else {
                reading
            });
        }
    }

    /// The note with this number closed in front of `end`.
    pub(super) fn end_note(&mut self, number: usize, end: usize) {
        self.notes_open -= 1;
        self.reading = None;
        if let Some((start, note_end)) = self.pass_notes.read.get_mut(number) {
            *note_end = Some(end);
            self.pass_notes.nested |= !self.notes.is_first_pass() && self.last_caret > Some(*start);
        }
    }

    /// The closer at `closer` took what stands between it and the scan as its tail.
    pub(super) fn record_tail(&mut self, closer: usize) {
        if let Some(reading) = &mut self.reading {
            let tail = self.b.get(closer + 2..self.i.saturating_sub(1)).unwrap_or_default();
            if FORM_START.find(tail).is_some() {
                reading.tail(closer);
            }
        }
    }

    /// Makes the note at `i` text when it does not close, where the record of a note in front of it
    /// can tell.
    fn settle_note(&mut self, i: usize) {
        let room = self.room();
        if self.reading.is_some() || room == 0 || self.notes.ahead {
            return;
        }
        // With no note open at most one such read in a pass goes on to the end.
        if self.notes_open == 0 && self.notes.is_hidden(i) && !self.notes.own.is_spent() {
            let end = self.close_ahead(i);
            self.notes.found_hidden(i, end);
        }
        if self.notes.can_settle(i) && self.note_closes(i, room) == Some(false) {
            self.notes.keep_as_text(i);
        }
    }

    /// Reads the note at `start` ahead of the scan as this pass reads it, its caret pairs opening;
    /// returns where it closes. A note hidden from the first pass so costs no pass of its own.
    fn close_ahead(&mut self, start: usize) -> Option<usize> {
        let mut ahead_bufs = Bufs {
            memo: std::mem::take(self.memo),
            ..Bufs::default()
        };
        let mut ahead = self.ahead_of(start, &mut ahead_bufs);
        ahead.notes.ahead = true;
        let mut end = None;
        while end.is_none() && ahead.advance() {
            end = ahead.pass_notes.read.first().and_then(|note| note.1);
        }
        ahead.notes.ahead = false;
        let read_to = ahead.i;
        *self.memo = ahead_bufs.memo;
        self.notes.own.spend(read_to - start);
        end
    }

    /// A scan that reads on from the note at `start`, with the entries in front taking room.
    fn ahead_of<'b>(&'b mut self, start: usize, bufs: &'b mut Bufs) -> Scanner<'b, 'e, 'a> {
        let in_front = self.depth();
        let site = Site { c: self.c, env: self.env, arena: self.arena };
        let mut ahead = Scanner::new(site, Vec::new(), bufs, self.images, self.notes);
        ahead.text_notes_gone = in_front;
        ahead.open_images = self.open_images;
        ahead.alts = AltRead::ahead(&self.alts, start);
        ahead.caption_done = self.caption_done;
        ahead.i = start;
        ahead.push_bracket(start, start + 2, BKind::Footnote { number: 0 });
        ahead
    }

    /// Whether the note at `i` closes, or `None` where the reads of notes on their own are used up.
    fn note_closes(&mut self, i: usize, room: usize) -> Option<bool> {
        let known = self.notes.record.closes(i, room, false);
        if known.is_some() {
            return known;
        }
        // Half of the reads are kept for the notes whose answer is open even without what found no
        // room.
        let likely = self.notes.record.closes(i, room, true);
        let own = self.notes.own;
        if likely.map_or(own.is_spent(), |_| own.is_half_spent()) {
            return likely;
        }
        self.closes_on_its_own(i, room, false)
            .or_else(|| self.closes_on_its_own(i, room, true))
    }

    fn closes_on_its_own(&mut self, i: usize, room: usize, whole: bool) -> Option<bool> {
        if self.notes.own.is_spent() {
            return None;
        }
        let ahead = self.read_ahead(i, whole);
        self.notes
            .record
            .learn(ahead, self.t)
            .or_else(|| self.notes.record.closes(i, room, false))
    }

    /// Reads the note at `start` ahead of the scan, which has room for it: up to its closer, to the
    /// end of the content or, unless it is to be read `whole`, to where the record reads alike.
    fn read_ahead(&mut self, start: usize, whole: bool) -> Ahead {
        let mut bufs = Bufs {
            memo: std::mem::take(self.memo),
            ..Bufs::default()
        };
        let mut ahead = self.ahead_of(start, &mut bufs);
        let outcome = ahead.read_note(whole);
        let end = ahead.i;
        *self.memo = bufs.memo;
        self.notes.own.spend(end - start);
        outcome
    }

    /// Reads on until the only note that is open closes; see `read_ahead`.
    fn read_note(&mut self, whole: bool) -> Ahead {
        while let Some(reading) = &self.reading {
            let open = self.brackets.len().saturating_sub(1);
            if !whole && let Some(number) = self.notes.record.meeting(reading, self.i, open) {
                return self.reading.take().map_or(Ahead::Closed, |reading| Ahead::Meets(reading, number, self.i));
            }
            if !self.advance() {
                return self.reading.take().map_or(Ahead::Closed, Ahead::Open);
            }
        }
        Ahead::Closed
    }

    /// In the content of a note, at any depth, a caret pair is text. Only a note that first forms in
    /// a pass has read one, and that pass stands where it is the last one within the bound.
    pub(super) fn nested_carets_to_text(&mut self) {
        let mut note_end = 0;
        let mut closers = Vec::new();
        for (number, tok) in self.toks.iter_mut().enumerate() {
            match &tok.k {
                K::Open {
                    kind: Kind::InlineFootnote,
                    close,
                    ..
                } => {
                    if number < note_end {
                        closers.push(*close);
                        tok.make_text(true);
                    } else {
                        note_end = *close;
                    }
                }
                K::Leaf {
                    node: Node::FootnoteRef(_),
                    ..
                } if number < note_end => tok.make_text(true),
                _ => {}
            }
        }
        for closer in closers {
            if let Some(tok) = self.toks.get_mut(closer) {
                tok.make_text(true);
            }
        }
    }
}
