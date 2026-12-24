//! The passes over one content that settle its images (C2-I-074) and its notes (C2-I-089).
use super::Env;
use super::alt_images::AltImages;
use super::content::Content;
use super::note_passes::{Notes, PassNotes};
use super::scan::probe::unformed;
use super::scan::{Bufs, MAX_PASSES, Read, Scanned, scan_pass};
use super::token::Tok;
use crate::Arena;

/// The passes of one content that build nodes in the arena of the document. Each later one is a
/// draft in an arena of its own, so discarded reads do not pile up in the document.
const BUILT_PASSES: usize = 3;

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
    let mut passes = Passes {
        c,
        env,
        bufs,
        known,
        images: AltImages::default(),
        built: 0,
        draft: None,
        unsettled: false,
    };
    let mut read = passes.settle_notes(toks);
    while passes.reads_again(&read) {
        read = passes.settle_notes(read.out.toks);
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
    /// The notes the last pass read with, when that was a draft.
    draft: Option<Notes>,
    /// Whether the last read ran out of passes before the notes stayed.
    unsettled: bool,
}

impl<'a> Passes<'_, '_, 'a> {
    /// Whether the images `read` shows ask for another read.
    fn reads_again(&mut self, read: &Read<'a>) -> bool {
        if !self.images.reveals() {
            let (text, depth_cap) = (&self.c.text, self.env.depth_cap);
            if self.unsettled {
                self.images.shorten(text);
            }
            return self.images.settle(&read.alts, text, depth_cap);
        }
        let images = self.images.settled();
        let unformed = unformed(self.c, self.env, self.bufs, &images, &read.alts.openers);
        self.images.refuse(unformed);
        true
    }

    /// Settles the notes from the start for one set of images: runs passes until the notes stay.
    fn settle_notes(&mut self, toks: Vec<Tok<'a>>) -> Read<'a> {
        self.images.start_read();
        let mut notes = Notes::default();
        let (mut read, mut pass) = self.pass(toks, &notes);
        self.images.end_pass(&mut read.alts);
        self.unsettled = true;
        for _ in 0..MAX_PASSES {
            if !notes.narrow(pass, &self.c.text) {
                self.unsettled = false;
                break;
            }
            self.bufs.comments = std::mem::take(&mut read.out.comments);
            (read, pass) = self.pass(read.out.toks, &notes);
            self.images.end_pass(&mut read.alts);
        }
        read
    }

    fn pass(&mut self, toks: Vec<Tok<'a>>, notes: &Notes) -> (Read<'a>, PassNotes) {
        if self.built == BUILT_PASSES {
            self.draft = Some(notes.clone());
            return self.draft_pass(toks, notes);
        }
        self.built += 1;
        scan_pass(self.c, self.env, toks, self.bufs, self.known, &self.images, notes)
    }

    /// A pass whose tokens are dropped; it hands `toks` back.
    fn draft_pass(&mut self, toks: Vec<Tok<'a>>, notes: &Notes) -> (Read<'a>, PassNotes) {
        let arena = Arena::new();
        let c = self.c.in_arena(&arena);
        let (read, pass) =
            scan_pass(&c, self.env, Vec::new(), self.bufs, self.known, &self.images, notes);
        let comments = read.out.comments;
        let out = Scanned { toks, comments };
        let alts = read.alts;
        (Read { out, alts }, pass)
    }

    /// Reads a content that ended on a draft once more, for its nodes.
    fn finish(self, out: Scanned<'a>) -> Scanned<'a> {
        let Some(notes) = self.draft else {
            return out;
        };
        self.bufs.comments = out.comments;
        scan_pass(self.c, self.env, out.toks, self.bufs, self.known, &self.images, &notes)
            .0
            .out
    }
}
