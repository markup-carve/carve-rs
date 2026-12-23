//! The passes over one content that settle its images (C2-I-074) and its notes (C2-I-089).
use super::Env;
use super::alt_images::AltImages;
use super::content::Content;
use super::note_passes::{Notes, PassNotes};
use super::scan::probe::probe;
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
        images: AltImages::new(!env.link_keys.is_empty()),
        built: 0,
        unsettled: None,
        draft: None,
    };
    let mut read = passes.settle_notes(toks);
    while passes.refuse_images(&read) {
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
    /// The first note the last read left open to change when its passes ran out.
    unsettled: Option<usize>,
    /// The notes the last pass read with, when that was a draft.
    draft: Option<Notes>,
}

impl<'a> Passes<'_, '_, 'a> {
    /// Whether the images `read` shows ask for another read.
    fn refuse_images(&mut self, read: &Read<'a>) -> bool {
        let text = &self.c.text;
        if !self.images.reveals() {
            return self.images.refuse(&read.alts, text, self.unsettled);
        }
        let probed = probe(self.c, self.env, self.bufs, &read.alts.openers);
        self.images.refuse_probed(&read.alts, &probed, text);
        true
    }

    /// Settles the notes from the start for one set of images, and once more where that showed
    /// another `%%` to be alt text.
    fn settle_notes(&mut self, toks: Vec<Tok<'a>>) -> Read<'a> {
        self.images.start_read();
        let (read, restart) = self.narrow_notes(toks, true);
        if restart {
            return self.narrow_notes(read.out.toks, false).0;
        }
        read
    }

    /// Runs passes until the notes stay, or with `restarts` until a pass after the first shows a
    /// `%%` in an image that an earlier one read as a comment.
    fn narrow_notes(&mut self, toks: Vec<Tok<'a>>, restarts: bool) -> (Read<'a>, bool) {
        let mut notes = Notes::default();
        let (mut read, mut pass) = self.pass(toks, &notes);
        self.images.settle_kept(&mut read.alts);
        self.unsettled = None;
        for pass_number in 1..=MAX_PASSES {
            if !notes.narrow(pass, &self.c.text) {
                break;
            }
            self.bufs.comments = std::mem::take(&mut read.out.comments);
            (read, pass) = self.pass(read.out.toks, &notes);
            if self.images.settle_kept(&mut read.alts) && restarts {
                return (read, true);
            }
            if pass_number == MAX_PASSES {
                let open = pass.failed.iter().min().copied();
                self.unsettled = open.filter(|_| notes.narrow(pass, &self.c.text));
                break;
            }
        }
        (read, false)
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
