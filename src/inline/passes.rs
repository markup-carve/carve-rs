//! The passes over one content that settle its images (C2-I-074) and its notes (C2-I-089).
use super::Env;
use super::content::Content;
use super::note_passes::{Notes, PassNotes};
use super::scan::{Bufs, MAX_PASSES, Read, Scanned, scan_pass};
use super::token::Tok;
use std::collections::HashSet;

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
    let (read, refused) = passes.narrow(toks);
    let Some(refused) = refused else {
        return read.out;
    };
    passes.with_lost_images(read, refused)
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
        let mut notes_moved = notes.narrow(pass, &self.c.text, !read.pct_in_image);
        if !read.pct_in_image && !notes_moved {
            return (read, None);
        }
        let mut any_note_moved = notes_moved;
        let mut refused: Option<HashSet<usize>> = read.pct_in_image.then(|| unformed(&read).collect());
        for pass_number in 0..MAX_PASSES {
            let (next, pass) = self.again(read.out, refused.as_ref(), &notes);
            read = next;
            let images_moved = match refused.as_mut() {
                Some(refused) => {
                    let moved = refuse(refused, unformed(&read));
                    if moved && pass_number == MAX_PASSES / 2 {
                        self.refuse_unread(refused, &read);
                    }
                    moved
                }
                None if read.pct_in_image => {
                    refused = Some(unformed(&read).collect());
                    true
                }
                None => false,
            };
            // Advance the note reading even when the image set changes, so the
            // last bounded pass returns tokens scanned with the settled notes.
            notes_moved = notes.narrow(pass, &self.c.text, !images_moved);
            any_note_moved |= notes_moved;
            if !notes_moved && !images_moved {
                break;
            }
        }
        (read, refused.filter(|_| any_note_moved))
    }

    /// C2-I-074: an image forms when its `%%` is read as text and the notes have settled. One that
    /// `narrow` lost before they had is read again as an image.
    fn with_lost_images(&mut self, narrowed: Read<'a>, mut refused: HashSet<usize>) -> Scanned<'a> {
        // The stacks belong to the read that is returned.
        let stacks = self.bufs.stacks.take();
        self.bufs.stacks = stacks.as_ref().map(|_| Vec::new());
        let text = self.settle_notes(Vec::new(), None);
        let kept: HashSet<usize> = narrowed.formed.iter().copied().collect();
        let mut lost: HashSet<usize> = text.pct_images.iter().copied().collect();
        lost.retain(|image| refused.contains(image) || !kept.contains(image));
        if lost.is_empty() {
            self.bufs.stacks = stacks;
            return narrowed.out;
        }
        refused.retain(|image| !lost.contains(image));
        let mut read = self.settle_notes(text.out.toks, Some(&refused));
        for pass_number in 0..MAX_PASSES {
            if !refuse(&mut refused, unformed(&read)) {
                break;
            }
            if pass_number == MAX_PASSES / 2 {
                self.refuse_unread(&mut refused, &read);
            }
            read = self.settle_notes(read.out.toks, Some(&refused));
        }
        if read.pct_images.iter().any(|image| lost.contains(image)) {
            read.out
        } else {
            self.bufs.stacks = stacks;
            narrowed.out
        }
    }

    /// Refuses every image that did not form in `read`, also the ones no pass has read as an opener,
    /// so the passes left settle the images.
    fn refuse_unread(&self, refused: &mut HashSet<usize>, read: &Read<'_>) {
        let formed: HashSet<usize> = read.formed.iter().copied().collect();
        let openers = self.c.text.match_indices("![").map(|(at, _)| at + 2);
        refused.extend(openers.filter(|opener| !formed.contains(opener)));
    }

    /// Settles the notes from the start for one set of refused images.
    fn settle_notes(&mut self, toks: Vec<Tok<'a>>, refused: Option<&HashSet<usize>>) -> Read<'a> {
        let mut notes = Notes::default();
        let (mut read, pass) = scan_pass(self.c, self.env, toks, self.bufs, self.known, refused, &notes);
        let mut moved = notes.narrow(pass, &self.c.text, true);
        for _ in 0..MAX_PASSES {
            if !moved {
                break;
            }
            let (next, pass) = self.again(read.out, refused, &notes);
            read = next;
            moved = notes.narrow(pass, &self.c.text, true);
        }
        read
    }

    fn again(
        &mut self,
        mut out: Scanned<'a>,
        refused: Option<&HashSet<usize>>,
        notes: &Notes,
    ) -> (Read<'a>, PassNotes) {
        self.bufs.comments = std::mem::take(&mut out.comments);
        scan_pass(self.c, self.env, out.toks, self.bufs, self.known, refused, notes)
    }
}

/// The image openers that formed no image.
fn unformed(read: &Read<'_>) -> impl Iterator<Item = usize> {
    let formed: HashSet<usize> = read.formed.iter().copied().collect();
    let openers = read.image_openers.iter().copied();
    openers.filter(move |opener| !formed.contains(opener))
}

/// Adds `images` to the refused ones; returns whether one is new.
fn refuse(refused: &mut HashSet<usize>, images: impl Iterator<Item = usize>) -> bool {
    let before = refused.len();
    refused.extend(images);
    refused.len() != before
}
