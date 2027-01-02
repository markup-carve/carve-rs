//! The passes over one content that settle its images (C2-I-074) and its notes (C2-I-089).
use super::Env;
use super::alt_images::AltImages;
use super::content::Content;
use super::note_passes::{Notes, OwnReads, PassNotes};
use super::rest_record::RestRecord;
use super::scan::{Bufs, MAX_PASSES, Mark, Read, Scanned, Site, Span, scan_pass};
use super::token::Tok;
use super::ContentKind;
use crate::Arena;

#[cfg(test)]
pub(super) mod modes;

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
        overran: false,
        short_reads: 0,
        rest: None,
    };
    #[cfg(test)]
    if modes::mode() == modes::Mode::Literal {
        return passes.read_literally(toks);
    }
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
    #[cfg(test)]
    {
        passes.images.is_guess |= modes::mode() == modes::Mode::Second && passes.images.has_comments();
        passes.images.is_guess &= modes::mode() != modes::Mode::First;
    }
    // Without a note that a part may end in, the second reading hardly ever tells more than this one.
    let has_notes = passes.images.is_guess && memchr::memmem::find(c.text.as_bytes(), b"^[").is_some();
    #[cfg(test)]
    let has_notes = has_notes || (passes.images.is_guess && modes::mode() == modes::Mode::Second);
    if has_notes && env.kind != ContentKind::Cell {
        read = passes.read_second(read);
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
    /// Whether a later pass of the last read ran on past the part that the first one found.
    overran: bool,
    /// The bytes that passes may still read in vain behind a first pass that stopped short.
    short_reads: usize,
    /// What the last read of a part that came to the end of the content tells of the parts behind.
    rest: Option<RestRecord>,
}

impl<'r, 'e, 'a> Passes<'r, 'e, 'a> {
    const fn site(&self) -> Site<'r, 'e, 'a> {
        Site { c: self.c, env: self.env, arena: self.env.arena }
    }

    /// The content for a read whose nodes are dropped with `arena`.
    const fn draft<'d>(&self, arena: &'d Arena) -> Site<'r, 'e, 'd>
    where
        'a: 'd,
    {
        Site { c: self.c, env: self.env, arena }
    }

    /// Whether the images `read` shows from `from` on ask for another read.
    fn reads_again(&mut self, read: &Read<'_>, from: usize) -> bool {
        let part = from..read.end.at;
        let content = (self.c.text.as_str(), self.env.depth_cap);
        self.images.settle_part(&read.alts, !self.unsettled, &part, content)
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
        self.overran = false;
        let mut notes = Notes::new(self.own);
        let (mut read, mut found) = pass(self, toks, &mut notes);
        self.images.end_pass(&mut read.alts);
        self.unsettled = true;
        for _ in 0..MAX_PASSES {
            if !notes.narrow(&mut found, &self.c.text) {
                self.unsettled = false;
                break;
            }
            if self.overran {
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
        scan_pass(self.site(), toks, self.bufs, &self.whole(start), &self.images, notes)
    }

    const fn whole<'m>(&self, start: &'m Mark) -> Span<'m> {
        Span {
            from: start,
            goal: usize::MAX,
            may_stop_short: false,
            known: self.known,
            records: false,
            rest: None,
        }
    }

    /// A pass whose tokens are dropped; it hands `toks` back.
    fn draft_pass(&mut self, toks: Vec<Tok<'a>>, start: &Mark, notes: &mut Notes) -> (Read<'a>, PassNotes) {
        let arena = Arena::new();
        let site = self.draft(&arena);
        let span = self.whole(start);
        let (read, pass) = scan_pass(site, Vec::new(), self.bufs, &span, &self.images, notes);
        let comments = read.out.comments;
        let out = Scanned { toks, comments };
        (Read { out, ..read }, pass)
    }

    /// The reads guessed: the second reading settles the `%%` instead, where it can tell each of them.
    /// The guess stands where it shows more images, so that none is lost.
    fn read_second(&mut self, read: Read<'a>) -> Read<'a> {
        let Some(comments) = super::second::settle(self.c, self.env, self.bufs) else {
            return read;
        };
        let start = Mark::default();
        let shown = read.alts.images().len();
        #[cfg(test)]
        let shown = if modes::mode() == modes::Mode::Second { 0 } else { shown };
        let guessed = std::mem::replace(&mut self.images, AltImages::of_comments(comments));
        let own = std::mem::replace(&mut self.own, OwnReads::new(self.c.text.len()));
        let read = self.settle_notes(read.out.toks, &start);
        if read.alts.images().len() >= shown && !self.reads_again(&read, 0) {
            #[cfg(test)]
            modes::count_settled();
            return read;
        }
        self.images = guessed;
        self.own = own;
        self.settle_notes(read.out.toks, &start)
    }

    /// Settles the content part by part (C2-I-074), so that the bound on the reads of one part
    /// does not depend on what stands in front of it. What is settled by then stays.
    ///
    /// Where a part takes too many reads to settle each `%%` exactly, the parts are read once more
    /// from the start, and may then end behind a first pass that stops in an open note. That settles
    /// notes which each stay open in the first pass, but it makes more parts, which may take more
    /// reads. So it counts only as far as its reads are exact.
    fn read_parts(&mut self) {
        let (own, comments, is_guess) = (self.own, self.images.comments(), self.images.is_guess);
        self.short_reads = 0;
        if self.read_each_part().is_none() {
            return;
        }
        let first_own = std::mem::replace(&mut self.own, own);
        let first = self.images.start_exact(comments);
        self.short_reads = self.c.text.len();
        let exact_to = self.read_each_part();
        self.images.is_guess = is_guess || exact_to.is_some();
        self.images.end_exact(&first, exact_to.unwrap_or(usize::MAX));
        self.own = self.own.max(first_own);
    }

    /// Reads the content part by part. Returns where the first part starts that exact reads did not
    /// settle.
    fn read_each_part(&mut self) -> Option<usize> {
        let length = self.c.text.len();
        let full = DRAFT_BYTES.max(DRAFT_PER_BYTE * length);
        let mut part = Part::new(length);
        self.rest = None;
        self.images.start_part();
        while part.from.at < length {
            let arena = Arena::new();
            let site = self.draft(&arena);
            let full = full + arena.allocated_bytes();
            let mut toks = Vec::new();
            while part.from.at < length && arena.allocated_bytes() <= full {
                toks = self.read_part(site, toks, &mut part);
            }
        }
        self.images.start_part();
        part.inexact_from
    }

    /// Reads the part once, and goes on to the next one when nothing in it is left to settle.
    fn read_part<'d>(&mut self, site: Site<'_, '_, 'd>, toks: Vec<Tok<'d>>, part: &mut Part) -> Vec<Tok<'d>>
    where
        'a: 'd,
    {
        let goal = if part.ahead == 0 { usize::MAX } else { part.from.goal() };
        let mut read = self.scan_part(site, toks, part, goal);
        if self.overran {
            // Most often a note is left open: the part takes the rest of the content.
            read = self.scan_part(site, read.out.toks, part, usize::MAX);
        }
        self.bufs.comments = std::mem::take(&mut read.out.comments);
        self.images.use_up(part.is_used_up(read.end.at));
        let reads_again = self.reads_again(&read, part.from.at);
        if self.images.is_hasty() || !reads_again && self.unsettled {
            part.inexact_from.get_or_insert(part.from.at);
            if self.images.is_exact_only() {
                part.from = Mark::end(self.c.text.len());
                return read.out.toks;
            }
        }
        if !reads_again {
            let range = part.from.at..read.end.at;
            self.images.end_part(&range, &read.alts, &self.c.text);
            part.end(read.end);
        }
        read.out.toks
    }

    /// One read of a part. It `overran` where a pass ended behind the part that the first one found.
    fn scan_part<'d>(
        &mut self,
        site: Site<'_, '_, 'd>,
        toks: Vec<Tok<'d>>,
        part: &mut Part,
        goal: usize,
    ) -> Read<'d>
    where
        'a: 'd,
    {
        let mut goal = goal;
        let mut is_first = true;
        let mut is_short = false;
        let mut spent = 0;
        let own = self.own;
        let read = self.narrow_notes(toks, |passes, toks, notes| {
            let span = Span {
                from: &part.from,
                goal,
                may_stop_short: is_first && goal != usize::MAX && passes.short_reads > 0,
                known: 0,
                records: is_first && passes.images.may_record(),
                rest: passes.rest.as_ref(),
            };
            let (mut read, found) = scan_pass(site, toks, passes.bufs, &span, &passes.images, notes);
            spent += read.end.at - part.from.at;
            if let Some(rest) = read.rest.take()
                && read.end.at == site.c.text.len()
                && !found.caret_in_note
            {
                passes.rest = Some(rest.finish());
                passes.images.start_record();
            }
            // The later passes read the part that the first one found, or grow it where that one
            // stopped short.
            if is_first {
                is_short = read.is_short;
            } else if !is_short {
                passes.overran |= read.end.at != goal;
            } else {
                passes.overran = read.end.at == site.c.text.len();
            }
            is_first = false;
            goal = read.end.at;
            (read, found)
        });
        self.overran |= is_short && self.unsettled;
        if is_short && self.overran {
            // The part is read as if this had not been: it takes nothing from the other allowances.
            let own = std::mem::replace(&mut self.own, own);
            self.short_reads = self.short_reads.saturating_sub(spent + own.spent_since(self.own));
        } else {
            part.spent += spent;
        }
        read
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
        scan_pass(self.site(), out.toks, self.bufs, &span, &self.images, &mut notes)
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
    /// Where the first part starts that exact reads did not settle.
    inexact_from: Option<usize>,
}

impl Part {
    fn new(length: usize) -> Self {
        Self {
            from: Mark::default(),
            spent: 0,
            ahead: FREE_AHEAD + READS_AHEAD * length,
            inexact_from: None,
        }
    }

    /// What the reads of the part take of the allowance when it ends at `end`.
    const fn spent_ahead(&self, end: usize) -> usize {
        self.spent.saturating_sub(READS_OF_PART * (end - self.from.at))
    }

    const fn is_used_up(&self, end: usize) -> bool {
        self.spent_ahead(end) >= self.ahead
    }

    /// Goes on behind the part, which ended at `end`.
    fn end(&mut self, end: Mark) {
        self.ahead = self.ahead.saturating_sub(self.spent_ahead(end.at));
        self.spent = 0;
        self.from = end;
    }
}
