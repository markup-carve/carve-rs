//! The passes over one content that settle its images (C2-I-074) and its notes (C2-I-089).
use super::Env;
use super::content::Content;
use super::note_passes::{Notes, PassNotes};
use super::scan::{Bufs, MAX_PASSES, Read, Scanned, scan_pass};
use super::token::Tok;
use std::collections::{BTreeSet, HashSet};

/// Runs the scan over one content. A `%%` inside an open image is alt source
/// only when that image forms, so a scan that met one runs again with the
/// images that formed, until that set stops narrowing (C2-I-024, C2-I-074).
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
    let (read, formed) = passes.narrow(toks);
    let Some(formed) = formed else {
        return read.out;
    };
    passes.with_lost_images(read.out, formed)
}

struct Passes<'r, 'e, 'a> {
    c: &'r Content<'e, 'a>,
    env: &'r Env<'e, 'a>,
    bufs: &'r mut Bufs,
    known: usize,
}

impl<'a> Passes<'_, '_, 'a> {
    /// Narrows the images and the notes in the same passes. Returns the images too when a `%%` was
    /// read as alt source and a note moved, since an image may then be lost over a note reading that
    /// did not last.
    fn narrow(&mut self, toks: Vec<Tok<'a>>) -> (Read<'a>, Option<HashSet<usize>>) {
        let mut notes = Notes::default();
        let (mut read, pass) = scan_pass(self.c, self.env, toks, self.bufs, self.known, None, &notes);
        let mut pct = read.pct_in_image;
        let mut notes_moved = notes.narrow(pass, &self.c.text, !pct);
        if !pct && !notes_moved {
            return (read, None);
        }
        let mut any_note_moved = notes_moved;
        let mut formed: Option<HashSet<usize>> =
            pct.then(|| std::mem::take(&mut read.formed).into_iter().collect());
        for _ in 0..MAX_PASSES {
            let (next, pass) = self.again(read.out, formed.as_ref(), &notes);
            read = next;
            let images_moved = match formed.as_mut() {
                Some(images) => keep_formed(images, &read.formed),
                None if read.pct_in_image && !pct => {
                    formed = Some(std::mem::take(&mut read.formed).into_iter().collect());
                    true
                }
                None => false,
            };
            // Advance the note reading even when the image set changes, so the
            // last bounded pass returns tokens scanned with the settled notes.
            notes_moved = notes.narrow(pass, &self.c.text, !images_moved);
            any_note_moved |= notes_moved;
            pct |= read.pct_in_image;
            if !notes_moved && !images_moved {
                break;
            }
        }
        (read, formed.filter(|_| any_note_moved))
    }

    /// C2-I-074: an image forms when its `%%` is read as text and the notes have settled. One that
    /// `narrow` lost before they had is read again as an image.
    fn with_lost_images(&mut self, narrowed: Scanned<'a>, formed: HashSet<usize>) -> Scanned<'a> {
        // The stacks belong to the read that is returned.
        let stacks = self.bufs.stacks.take();
        self.bufs.stacks = stacks.as_ref().map(|_| Vec::new());
        let text = self.settle_notes(Vec::new(), None);
        let mut lost: HashSet<usize> = pct_images(&text).collect();
        lost.retain(|image| !formed.contains(image));
        if lost.is_empty() {
            self.bufs.stacks = stacks;
            return narrowed;
        }
        let mut images = formed;
        images.extend(&lost);
        let mut read = self.settle_notes(text.out.toks, Some(&images));
        for _ in 0..MAX_PASSES {
            if !keep_formed(&mut images, &read.formed) {
                break;
            }
            read = self.settle_notes(read.out.toks, Some(&images));
        }
        if pct_images(&read).any(|image| lost.contains(&image)) {
            read.out
        } else {
            self.bufs.stacks = stacks;
            narrowed
        }
    }

    /// Settles the notes from the start for one set of images. `cut_labels` are those of every pass.
    fn settle_notes(&mut self, toks: Vec<Tok<'a>>, images: Option<&HashSet<usize>>) -> Read<'a> {
        let mut notes = Notes::default();
        let (mut read, pass) = scan_pass(self.c, self.env, toks, self.bufs, self.known, images, &notes);
        let mut moved = notes.narrow(pass, &self.c.text, true);
        for _ in 0..MAX_PASSES {
            if !moved {
                break;
            }
            let mut cut_labels = std::mem::take(&mut read.cut_labels);
            let (next, pass) = self.again(read.out, images, &notes);
            read = next;
            read.cut_labels.append(&mut cut_labels);
            moved = notes.narrow(pass, &self.c.text, true);
        }
        read
    }

    fn again(
        &mut self,
        mut out: Scanned<'a>,
        images: Option<&HashSet<usize>>,
        notes: &Notes,
    ) -> (Read<'a>, PassNotes) {
        self.bufs.comments = std::mem::take(&mut out.comments);
        scan_pass(self.c, self.env, out.toks, self.bufs, self.known, images, notes)
    }
}

/// The images with a `%%` in the alt text, except where it cut a label there: read as text, it may
/// leave the image without its `]`.
fn pct_images(read: &Read<'_>) -> impl Iterator<Item = usize> {
    let cuts: BTreeSet<usize> = read.cut_labels.iter().copied().collect();
    let alts = read.pct_images.iter();
    alts.filter(move |alt| cuts.range((*alt).clone()).next().is_none())
        .map(|alt| alt.start)
}

/// Keeps the images that formed again; returns whether one did not.
fn keep_formed(images: &mut HashSet<usize>, formed: &[usize]) -> bool {
    let before = images.len();
    let formed: HashSet<usize> = formed.iter().copied().collect();
    images.retain(|start| formed.contains(start));
    images.len() != before
}
