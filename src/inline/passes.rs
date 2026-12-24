//! The passes over one content that settle its images (C2-I-074) and its notes (C2-I-089).
use super::Env;
use super::alt_images::AltImages;
use super::content::Content;
use super::note_passes::{Notes, OwnReads, PassNotes};
use super::rest_record::RestRecord;
use super::scan::{Bufs, MAX_PASSES, Mark, Read, Scanned, Span, scan_pass};
use super::token::Tok;
use super::ContentKind;
use crate::Arena;

/// The passes of one content that build nodes in the arena of the document. Each later one is a
/// draft in an arena of its own, so discarded reads do not pile up in the document.
const BUILT_PASSES: usize = 3;

/// The passes may read each byte of a part this often. What a part takes beyond that, where an
/// opener looks far ahead for its closer and then ends near, comes out of an allowance of the
/// content: this many bytes, and this many times its length. Then the rest is one part.
const READS_OF_PART: usize = 64;
const FREE_AHEAD: usize = 1 << 14;
const READS_AHEAD: usize = 8;

/// The reads of the parts share an arena until it holds this many bytes, or this many times the
/// content.
const DRAFT_BYTES: usize = 1 << 16;
const DRAFT_PER_BYTE: usize = 4;

/// Runs the scan over one content. A `%%` inside an open image is alt source
/// only when that image forms, so a scan that met one runs again (C2-I-024,
/// C2-I-074). Caret pairs open in the first pass; a note that closed with one
/// inside reads it as text in the next, and one that then stays open is text
/// with its caret pairs ordinary (C2-I-089).
#[must_use]
pub fn scan<'a>(
    c: &Content<'_, 'a>,
    env: &Env<'_, 'a>,
    toks: Vec<Tok<'a>>,
    bufs: &mut Bufs,
    known: usize,
) -> Scanned<'a> {
    bufs.memo.start(&c.text);
    let mut passes = Passes {
        c,
        env,
        bufs,
        known,
        images: AltImages::default(),
        built: 0,
        own: OwnReads::new(c.text.len()),
        drafted: false,
        last_notes: Notes::default(),
        unsettled: false,
        rest: None,
    };
    let start = Mark::default();
    let mut in_parts = env.kind == ContentKind::Cell;
    let mut read = passes.settle_notes(toks, &start);
    while passes.images.is_unsettled() {
        if !in_parts && passes.images.exceeds_whole(&c.text) {
            in_parts = true;
            passes.read_parts();
        } else if !passes.reads_again(&read, 0) {
            break;
        }
        // Behind the parts this builds the tokens with every comment in place.
        read = passes.settle_notes(read.out.toks, &start);
    }
    passes.finish(read.out)
}

struct Passes<'r, 'e, 'a> {
    c: &'r Content<'e, 'a>,
    env: &'r Env<'e, 'a>,
    bufs: &'r mut Bufs,
    known: usize,
    images: AltImages,
    built: usize,
    /// What the notes of the content may still read on their own.
    own: OwnReads,
    /// Whether the last pass over the whole content was a draft, and the notes as it left them.
    drafted: bool,
    last_notes: Notes,
    /// Whether the last read ran out of passes before the notes stayed.
    unsettled: bool,
    /// What the last read of a part that came to the end of the content tells of the parts behind.
    rest: Option<RestRecord>,
}

impl<'a> Passes<'_, '_, 'a> {
    /// Whether the images `read` shows from `from` on ask for another read.
    fn reads_again(&mut self, read: &Read<'_>, from: usize) -> bool {
        let part = from..read.end.at;
        let content = (self.c.text.as_str(), self.env.depth_cap);
        self.images.settle(&read.alts, !self.unsettled, &part, content)
    }

    /// Settles the notes from the start for one set of images.
    fn settle_notes(&mut self, toks: Vec<Tok<'a>>, start: &Mark) -> Read<'a> {
        self.narrow_notes(toks, |passes, toks, notes| passes.pass(toks, start, notes))
    }

    /// Runs passes from no known note on until the notes stay.
    fn narrow_notes<'d>(
        &mut self,
        toks: Vec<Tok<'d>>,
        mut pass: impl FnMut(&mut Self, Vec<Tok<'d>>, &mut Notes) -> (Read<'d>, PassNotes),
    ) -> Read<'d> {
        self.images.start_read();
        let mut notes = Notes::new(self.own);
        let (mut read, mut found) = pass(self, toks, &mut notes);
        self.images.end_pass(&mut read.alts);
        self.unsettled = true;
        for _ in 0..MAX_PASSES {
            if !notes.narrow(found) {
                self.unsettled = false;
                break;
            }
            self.bufs.comments = std::mem::take(&mut read.out.comments);
            (read, found) = pass(self, read.out.toks, &mut notes);
            self.images.end_pass(&mut read.alts);
        }
        self.own = notes.own;
        // Only a content that ended on a draft is read once more with them.
        if self.drafted {
            self.last_notes = notes;
        }
        read
    }

    fn pass(&mut self, toks: Vec<Tok<'a>>, start: &Mark, notes: &mut Notes) -> (Read<'a>, PassNotes) {
        if self.built == BUILT_PASSES {
            self.drafted = true;
            return self.draft_pass(toks, start, notes);
        }
        self.built += 1;
        scan_pass(self.c, self.env, toks, self.bufs, &self.whole(start), &self.images, notes)
    }

    const fn whole<'m>(&self, start: &'m Mark) -> Span<'m> {
        Span {
            from: start,
            goal: usize::MAX,
            known: self.known,
            records: false,
            rest: None,
        }
    }

    /// A pass whose tokens are dropped; it hands `toks` back.
    fn draft_pass(&mut self, toks: Vec<Tok<'a>>, start: &Mark, notes: &mut Notes) -> (Read<'a>, PassNotes) {
        let arena = Arena::new();
        let c = self.c.in_arena(&arena);
        let span = self.whole(start);
        let (read, pass) = scan_pass(&c, self.env, Vec::new(), self.bufs, &span, &self.images, notes);
        let comments = read.out.comments;
        let out = Scanned { toks, comments };
        (Read { out, ..read }, pass)
    }

    /// Settles the content part by part (C2-I-074), so that the bound on the reads of one part
    /// does not depend on what stands in front of it. What is settled by then stays.
    fn read_parts(&mut self) {
        let length = self.c.text.len();
        let full = DRAFT_BYTES.max(DRAFT_PER_BYTE * length);
        let mut part = Part::new(length);
        self.images.start_part();
        while part.from.at < length {
            let arena = Arena::new();
            let c = self.c.in_arena(&arena);
            let full = full + arena.allocated_bytes();
            let mut toks = Vec::new();
            while part.from.at < length && arena.allocated_bytes() <= full {
                toks = self.read_part(&c, toks, &mut part);
            }
        }
        self.images.start_part();
    }

    /// Reads the part once, and goes on to the next one when nothing in it is left to settle.
    fn read_part<'d>(&mut self, c: &Content<'_, 'd>, toks: Vec<Tok<'d>>, part: &mut Part) -> Vec<Tok<'d>>
    where
        'a: 'd,
    {
        let goal = if part.ahead == 0 { usize::MAX } else { part.from.goal() };
        let (mut read, same_end) = self.scan_part(c, toks, part, goal);
        if !same_end {
            // Most often a note is left open: the part takes the rest of the content.
            (read, _) = self.scan_part(c, read.out.toks, part, usize::MAX);
        }
        self.bufs.comments = std::mem::take(&mut read.out.comments);
        if !self.reads_again(&read, part.from.at) {
            let range = part.from.at..read.end.at;
            self.images.end_part(&range, &read.alts, &self.c.text);
            part.end(read.end);
        }
        read.out.toks
    }

    /// One read of a part; tells whether each pass ended where the first one did.
    fn scan_part<'d>(
        &mut self,
        c: &Content<'_, 'd>,
        toks: Vec<Tok<'d>>,
        part: &mut Part,
        goal: usize,
    ) -> (Read<'d>, bool)
    where
        'a: 'd,
    {
        let mut goal = goal;
        let mut first_end = None;
        let mut same_end = true;
        let mut spent = 0;
        let read = self.narrow_notes(toks, |passes, toks, notes| {
            let span = Span {
                from: &part.from,
                goal,
                known: 0,
                records: first_end.is_none() && passes.images.may_record(),
                rest: passes.rest.as_ref(),
            };
            let (mut read, found) = scan_pass(c, passes.env, toks, passes.bufs, &span, &passes.images, notes);
            spent += read.end.at - part.from.at;
            if let Some(rest) = read.rest.take()
                && read.end.at == c.text.len()
                && !found.caret_in_note
            {
                passes.rest = Some(rest.finish());
                passes.images.start_record();
            }
            // The later passes read the part that the first one found.
            goal = *first_end.get_or_insert(read.end.at);
            same_end &= read.end.at == goal;
            (read, found)
        });
        part.spent += spent;
        (read, same_end)
    }

    /// Reads a content that ended on a draft once more, for its nodes.
    fn finish(mut self, out: Scanned<'a>) -> Scanned<'a> {
        if !self.drafted {
            return out;
        }
        let mut notes = std::mem::take(&mut self.last_notes);
        notes.replay();
        self.bufs.comments = out.comments;
        let start = Mark::default();
        let span = self.whole(&start);
        scan_pass(self.c, self.env, out.toks, self.bufs, &span, &self.images, &mut notes)
            .0
            .out
    }
}

/// The part that is read, and what its reads may still take.
struct Part {
    from: Mark,
    /// The bytes its passes read so far.
    spent: usize,
    ahead: usize,
}

impl Part {
    fn new(length: usize) -> Self {
        Self {
            from: Mark::default(),
            spent: 0,
            ahead: FREE_AHEAD + READS_AHEAD * length,
        }
    }

    /// Goes on behind the part, which ended at `end`.
    fn end(&mut self, end: Mark) {
        let covered = READS_OF_PART * (end.at - self.from.at);
        self.ahead = self.ahead.saturating_sub(self.spent.saturating_sub(covered));
        self.spent = 0;
        self.from = end;
    }
}
