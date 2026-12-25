//! The passes over one content that settle its images (C2-I-074) and its notes (C2-I-089).
use super::Env;
use super::alt_images::AltImages;
use super::content::Content;
use super::note_passes::{Notes, OwnReads, PassNotes, ShortRead};
use super::note_record::NoteRecord;
use super::open_lines::LineRecords;
use super::rest_record::RestRecord;
use super::scan::{Bufs, KnownRest, MAX_PASSES, Mark, Read, Scanned, Span, scan_pass};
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

/// So many parts may be tried once more in vain.
const VAIN_RETRIES: usize = 8;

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
    bufs.entries.clear();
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
        records: None,
        ends: PartEnds::default(),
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
        if passes.ends.reopened {
            passes.start_over();
            in_parts = false;
            read = passes.settle_notes(read.out.toks, &start);
        }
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
    /// What the reads tell of the parts behind, once the content is read in parts.
    records: Option<Records>,
    ends: PartEnds,
}

#[derive(Default)]
struct Records {
    /// The last read in which every caret pair opened.
    rest: Option<RestRecord>,
    lines: LineRecords,
    notes: NoteRecord,
}

impl Records {
    /// The content reads as it did from `at` on.
    fn hold_from(&mut self, at: usize) {
        if let Some(rest) = &mut self.rest {
            rest.hold_from(at);
        }
        self.lines.hold_from(at);
        self.notes.hold_from(at);
    }
}

/// The notes that are text and open where a part ended, in source order.
#[derive(Default)]
struct PartEnds {
    notes: Vec<usize>,
    /// Whether the last read closed one of them after all, since a `%%` behind it was settled.
    reopened: bool,
    /// Whether that happened before, so that no part ends in a note.
    outside_notes: bool,
    vain: usize,
    /// The bytes that vain passes behind short ones took.
    short: usize,
}

impl PartEnds {
    fn add(&mut self, end: &Mark) {
        let last = self.notes.last().copied();
        self.notes.extend(end.text_notes().filter(|&start| last < Some(start)));
    }
}

/// What the passes of one read of a part came to so far.
#[derive(Default)]
struct PartPasses {
    /// Where the next one may end, and whether that is the end of the one in front.
    goal: usize,
    has_end: bool,
    ran_on: bool,
    caret_in_note: bool,
    /// The bytes they took.
    spent: usize,
}

/// One read of a part.
struct PartRead<'d> {
    read: Read<'d>,
    /// Whether a later pass ran on to the end of the content.
    ran_on: bool,
    /// Whether the first pass met a caret pair in an open note.
    caret_in_note: bool,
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
        self.images.start_read(self.records.is_some());
        let mut notes = Notes::new(self.own);
        let changed = self.images.take_changed();
        if let Some(records) = &mut self.records {
            records.hold_from(changed);
            notes.record = std::mem::take(&mut records.notes);
        }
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
            if notes.short == ShortRead::Failed {
                break;
            }
        }
        self.ends.reopened = self.ends.notes.iter().any(|&start| notes.has_closed(start));
        self.own = notes.own;
        if let Some(records) = &mut self.records {
            records.notes = std::mem::take(&mut notes.record);
        }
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
            known_rest: None,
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
        self.records = Some(Records::default());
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
        let mut read = self.scan_part_in_notes(c, toks, part, goal);
        self.bufs.comments = std::mem::take(&mut read.out.comments);
        if !self.reads_again(&read, part.from.at) {
            let range = part.from.at..read.end.at;
            self.images.end_part(&range, &read.alts, &self.c.text);
            self.ends.add(&read.end);
            // Behind a note that may close after all, each `%%` has to show that once more.
            if self.ends.notes.is_empty() {
                self.images.settle_rest(&range, &self.c.text);
            }
            part.end(read.end);
        }
        read.out.toks
    }

    /// Reads the part up to an end that every pass agrees on.
    fn scan_part_in_notes<'d>(&mut self, c: &Content<'_, 'd>, toks: Vec<Tok<'d>>, part: &mut Part, goal: usize) -> Read<'d>
    where
        'a: 'd,
    {
        let first = self.scan_part(c, toks, part, goal);
        let came_to_end = first.caret_in_note && first.read.end.at == c.text.len();
        if !first.ran_on && !came_to_end {
            return first.read;
        }
        // Most often a note is left open: the part takes the rest of the content.
        let whole = if first.ran_on {
            self.scan_part(c, first.read.out.toks, part, usize::MAX)
        } else {
            first
        };
        if self.ends.outside_notes || goal >= whole.read.end.at || self.ends.vain == VAIN_RETRIES {
            return whole.read;
        }
        // That read may tell that the note stays open, until a `%%` behind the note is settled.
        let again = self.scan_part(c, whole.read.out.toks, part, goal);
        if again.ran_on || again.read.end.at == c.text.len() {
            self.ends.vain += 1;
        }
        if again.ran_on {
            return self.scan_part(c, again.read.out.toks, part, usize::MAX).read;
        }
        again.read
    }

    /// One read of a part.
    fn scan_part<'d>(&mut self, c: &Content<'_, 'd>, toks: Vec<Tok<'d>>, part: &mut Part, goal: usize) -> PartRead<'d>
    where
        'a: 'd,
    {
        let mut so_far = PartPasses {
            goal,
            ..PartPasses::default()
        };
        let mut read = self.narrow_notes(toks, |passes, toks, notes| {
            let records = passes.records.take().unwrap_or_default();
            let span = Span {
                from: &part.from,
                goal: so_far.goal,
                known: 0,
                records: !so_far.has_end && passes.images.may_record(),
                known_rest: Some(KnownRest {
                    rest: records.rest.as_ref(),
                    lines: &records.lines,
                    in_notes: !passes.ends.outside_notes,
                    may_stop_short: passes.ends.short < c.text.len(),
                }),
            };
            let (mut read, found) = scan_pass(c, passes.env, toks, passes.bufs, &span, &passes.images, notes);
            passes.records = Some(records);
            passes.keep_rest(&mut read, found.caret_in_note);
            passes.follow(&mut so_far, read.end.at - part.from.at, &read, (&found, notes));
            (read, found)
        });
        part.spent += so_far.spent;
        self.keep_lines(&mut read);
        PartRead {
            read,
            ran_on: so_far.ran_on,
            caret_in_note: so_far.caret_in_note,
        }
    }

    /// Follows the pass that took `length` bytes. The later passes read the part that the first one
    /// found; the notes behind it are read ahead of the pass.
    fn follow(&mut self, so_far: &mut PartPasses, length: usize, read: &Read<'_>, (found, notes): (&PassNotes, &mut Notes)) {
        let end = read.end.at;
        so_far.spent += length;
        if !so_far.has_end {
            so_far.caret_in_note = found.caret_in_note;
            if found.stopped_short {
                notes.short = ShortRead::Stopped;
            }
        } else if end > so_far.goal {
            if end == self.c.text.len() {
                so_far.ran_on = true;
                if notes.short == ShortRead::Stopped {
                    notes.short = ShortRead::Failed;
                    self.ends.short += length;
                }
            }
            self.images.doubt_from(so_far.goal);
        }
        so_far.ran_on |= notes.short == ShortRead::Failed;
        so_far.has_end = true;
        so_far.goal = end;
    }

    /// A first pass that came to the end of the content tells the later parts of the rest.
    fn keep_rest(&mut self, read: &mut Read<'_>, caret_in_note: bool) {
        if let Some(records) = &mut self.records
            && let Some(rest) = read.rest.take()
            && read.end.at == self.c.text.len()
        {
            records.rest = Some(rest.finish(caret_in_note));
        }
    }

    fn keep_lines(&mut self, read: &mut Read<'_>) {
        if !self.unsettled
            && self.images.may_record()
            && let Some(mut lines) = read.lines.take()
            && let Some(records) = &mut self.records
        {
            let end = read.end.at;
            let entries = (read.alts.peak, self.env.depth_cap);
            lines.finish(end, end == self.c.text.len(), entries, &read.alts.formed);
            records.lines.finish(lines, read.alts.untold);
        }
    }

    /// Forgets all that was read: a note that a part ended in closes after all, so what the parts
    /// settled inside it does not hold. From now on no part ends in a note.
    fn start_over(&mut self) {
        self.images = AltImages::default();
        self.own = OwnReads::new(self.c.text.len());
        self.records = None;
        self.bufs.entries.clear();
        self.ends = PartEnds {
            outside_notes: true,
            ..PartEnds::default()
        };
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
