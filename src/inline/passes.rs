//! The passes over one content that settle its images (C2-I-074) and its notes (C2-I-089).
use super::Env;
use super::content::Content;
use super::note_passes::{Notes, PassNotes};
use super::scan::{Bufs, MAX_PASSES, Read, Scanned, scan_pass};
use super::token::Tok;
use std::collections::HashSet;
use std::ops::Range;

/// Runs the scan over one content. A `%%` inside an open image is alt source
/// only when that image forms, so a scan that met one runs again without the
/// images that did not, until every one left forms (C2-I-024, C2-I-074).
/// Caret pairs open in the first pass; a note that closed with one inside
/// reads it as text in the next, and one that then stays open is text with
/// its caret pairs ordinary (C2-I-089).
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
    };
    let narrowed = passes.narrow(toks);
    if narrowed.settled {
        narrowed.read.out
    } else if narrowed.capped {
        passes.settle_at_cap(narrowed.read)
    } else {
        passes.settle(narrowed.read.out.toks).out
    }
}

/// What the passes know of the images (C2-I-074).
#[derive(Default)]
pub(super) struct Images {
    /// The openers that form no image, by the start of the text behind them. Theirs keeps no `%%`.
    refused: HashSet<usize>,
    /// The openers that formed when the others are looked for: a `%%` cuts a label in an open image
    /// that is none of these, so the openers that it hid show up in one pass.
    looking: Option<HashSet<usize>>,
}

impl Images {
    fn after(read: &Read<'_>) -> Self {
        let mut images = Self::default();
        images.refuse(read, usize::MAX);
        images
    }

    /// Whether the open image keeps a `%%` as alt source, in a `label` or outside one.
    pub(super) fn keeps(&self, opener: usize, label: bool) -> bool {
        let looking = self.looking.as_ref().filter(|_| label);
        looking.map_or(!self.refused.contains(&opener), |formed| formed.contains(&opener))
    }

    /// Refuses the openers of `read` before `end` that formed no image; returns whether one is new.
    fn refuse(&mut self, read: &Read<'_>, end: usize) -> bool {
        let formed = openers_of(&read.formed);
        let before = self.refused.len();
        let unformed = read.image_openers.iter().filter(|opener| !formed.contains(opener));
        self.refused.extend(unformed.copied().filter(|&opener| opener < end));
        self.refused.len() != before
    }

    /// Takes in what a pass read. Halfway to the bound the openers that labels hide are looked for.
    fn advance(&mut self, read: &Read<'_>, end: usize, pass_number: usize) -> bool {
        let looked = self.looking.take().is_some();
        let moved = self.refuse(read, end);
        if moved && pass_number == MAX_PASSES / 2 {
            self.looking = Some(openers_of(&read.formed));
        }
        moved || looked
    }
}

fn openers_of(images: &[Range<usize>]) -> HashSet<usize> {
    images.iter().map(|alt| alt.start).collect()
}

/// The first `%%` kept as alt source where no image formed. Up to it the read is right.
fn first_misread(read: &Read<'_>) -> Option<usize> {
    let mut alts = read.formed.clone();
    alts.sort_unstable_by_key(|alt| alt.start);
    let mut alts = alts.into_iter().peekable();
    let mut end = 0;
    read.kept.iter().copied().find(|&at| {
        while let Some(alt) = alts.next_if(|alt| alt.start <= at) {
            end = end.max(alt.end);
        }
        at >= end
    })
}

/// The images and the notes narrowed in the same passes.
struct Narrowed<'a> {
    read: Read<'a>,
    /// Not when both moved: a note may rest on an image that did not last, or an image on such a note.
    settled: bool,
    /// The depth cap took an image opener as text.
    capped: bool,
}

struct Passes<'r, 'e, 'a> {
    c: &'r Content<'e, 'a>,
    env: &'r Env<'e, 'a>,
    bufs: &'r mut Bufs,
    known: usize,
}

impl<'a> Passes<'_, '_, 'a> {
    fn narrow(&mut self, toks: Vec<Tok<'a>>) -> Narrowed<'a> {
        let mut notes = Notes::default();
        let (mut read, pass) = scan_pass(self.c, self.env, toks, self.bufs, self.known, None, &notes);
        let mut notes_moved = notes.narrow(pass, &self.c.text, !read.pct_in_image);
        let mut any_note_moved = notes_moved;
        let mut capped = read.capped_image;
        if !read.pct_in_image && !notes_moved {
            return Narrowed { read, settled: true, capped };
        }
        let mut images = read.pct_in_image.then(|| Images::after(&read));
        for pass_number in 0..MAX_PASSES {
            let (next, pass) = self.again(read.out, images.as_ref(), &notes);
            read = next;
            let images_moved = match images.as_mut() {
                Some(images) => images.advance(&read, usize::MAX, pass_number),
                None if read.pct_in_image => {
                    images = Some(Images::after(&read));
                    true
                }
                None => false,
            };
            // Advance the note reading even when the image set changes, so the
            // last bounded pass returns tokens scanned with the settled notes.
            notes_moved = notes.narrow(pass, &self.c.text, !images_moved);
            any_note_moved |= notes_moved;
            capped |= read.capped_image;
            if !notes_moved && !images_moved {
                break;
            }
        }
        let settled = images.is_none() || !any_note_moved;
        Narrowed { read, settled, capped }
    }

    /// At the depth cap the notes settle together with the images (C2-I-118), so the narrowed read
    /// stays unless it lost an image.
    fn settle_at_cap(&mut self, narrowed: Read<'a>) -> Scanned<'a> {
        // The stacks belong to the read that is returned.
        let stacks = self.bufs.stacks.take();
        self.bufs.stacks = stacks.as_ref().map(|_| Vec::new());
        let read = self.settle(Vec::new());
        let formed = openers_of(&narrowed.formed);
        if read.formed.iter().any(|alt| !formed.contains(&alt.start)) {
            return read.out;
        }
        self.bufs.stacks = stacks;
        narrowed.out
    }

    /// C2-I-074: an image forms when its `%%` is read as text and the notes have settled, so each set
    /// of refused images settles the notes from the start. What stands behind the first misread `%%`
    /// may read otherwise once that is a comment, so at first only the openers before it are refused.
    fn settle(&mut self, toks: Vec<Tok<'a>>) -> Read<'a> {
        let mut read = self.settle_notes(toks, None);
        let mut images = Images::default();
        for pass_number in 0..=MAX_PASSES {
            let Some(misread) = first_misread(&read) else {
                break;
            };
            let end = if pass_number < MAX_PASSES / 2 { misread } else { usize::MAX };
            images.advance(&read, end, pass_number);
            read = self.settle_notes(read.out.toks, Some(&images));
        }
        read
    }

    /// Settles the notes from the start for one state of the images.
    fn settle_notes(&mut self, toks: Vec<Tok<'a>>, images: Option<&Images>) -> Read<'a> {
        let mut notes = Notes::default();
        let (mut read, pass) = scan_pass(self.c, self.env, toks, self.bufs, self.known, images, &notes);
        let mut moved = notes.narrow(pass, &self.c.text, true);
        for _ in 0..MAX_PASSES {
            if !moved {
                break;
            }
            let (next, pass) = self.again(read.out, images, &notes);
            read = next;
            moved = notes.narrow(pass, &self.c.text, true);
        }
        read
    }

    fn again(
        &mut self,
        mut out: Scanned<'a>,
        images: Option<&Images>,
        notes: &Notes,
    ) -> (Read<'a>, PassNotes) {
        self.bufs.comments = std::mem::take(&mut out.comments);
        scan_pass(self.c, self.env, out.toks, self.bufs, self.known, images, notes)
    }
}
