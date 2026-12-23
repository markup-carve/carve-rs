//! The passes over one content that settle its images (C2-I-074) and its notes (C2-I-089).
use super::Env;
use super::content::Content;
use super::note_passes::{Notes, PassNotes};
use super::scan::{Bufs, MAX_PASSES, Read, Scanned, scan_pass};
use super::token::Tok;
use std::collections::{BTreeSet, HashSet};
use std::ops::Range;

/// What a pass knows of the images whose alt text keeps a `%%` as source (C2-I-024, C2-I-074), each
/// by the start of that text.
#[derive(Clone, Copy)]
pub(super) enum Images<'r> {
    /// Nothing: every open one keeps it, except in a label.
    Unknown,
    /// Those that formed in the last pass; they too keep it except in a label.
    Formed(&'r HashSet<usize>),
    /// The openers that form none. Every other one keeps it, in a label too.
    Refused(&'r HashSet<usize>),
}

impl<'r> Images<'r> {
    fn formed(images: Option<&'r HashSet<usize>>) -> Self {
        images.map_or(Self::Unknown, Self::Formed)
    }
}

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
    };
    let (mut read, notes) = passes.first(toks);
    if !read.comment_in_image {
        let (narrowed, formed) = passes.narrow((read, notes));
        read = narrowed;
        // A later note pass may show an image that the first one did not read.
        if formed.is_none() && !read.comment_in_image {
            return read.out;
        }
    }
    let toks = match passes.read_exactly(read.out.toks) {
        Ok(read) => return read.out,
        Err(toks) => toks,
    };
    let first = passes.first(toks);
    let (read, formed) = passes.narrow(first);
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
    fn first(&mut self, toks: Vec<Tok<'a>>) -> (Read<'a>, PassNotes) {
        let notes = Notes::default();
        scan_pass(self.c, self.env, toks, self.bufs, self.known, Images::Unknown, &notes)
    }

    /// C2-I-074: an image forms when its `%%` is read as text and the notes have settled. Up to the
    /// first `%%` kept where no image formed the read is right, so the openers before it are refused
    /// and the notes settle anew. Gives the tokens back when that takes too many passes, or when the
    /// depth cap takes an image opener: there the notes settle together with the images (C2-I-118).
    fn read_exactly(&mut self, toks: Vec<Tok<'a>>) -> Result<Read<'a>, Vec<Tok<'a>>> {
        let mut refused = HashSet::new();
        let mut toks = toks;
        // Only a note opener in a comment changes how a later image reads.
        let notes = self.c.text.contains("^[");
        for _ in 0..=MAX_PASSES {
            let (read, settled) = self.settle_notes(toks, Images::Refused(&refused));
            if !settled || read.capped_image {
                return Err(read.out.toks);
            }
            let Some(misread) = first_misread(&read, &refused) else {
                return Ok(read);
            };
            let formed: HashSet<usize> = read.formed.iter().map(|alt| alt.start).collect();
            let openers = read.image_openers.iter().copied();
            let end = if notes { misread } else { usize::MAX };
            refused.extend(openers.filter(|opener| *opener <= end && !formed.contains(opener)));
            toks = read.out.toks;
        }
        Err(toks)
    }

    /// Narrows the images and the notes in the same passes. Returns the images too when a `%%` was
    /// read as alt source and a note moved, since an image may then be lost over a note reading that
    /// did not last.
    fn narrow(&mut self, first: (Read<'a>, PassNotes)) -> (Read<'a>, Option<HashSet<usize>>) {
        let mut notes = Notes::default();
        let (mut read, pass) = first;
        let mut pct = read.pct_in_image;
        let mut notes_moved = notes.narrow(pass, &self.c.text, !pct);
        if !pct && !notes_moved {
            return (read, None);
        }
        let mut any_note_moved = notes_moved;
        let mut formed: Option<HashSet<usize>> =
            pct.then(|| read.formed.iter().map(|alt| alt.start).collect());
        for _ in 0..MAX_PASSES {
            let (next, pass) = self.again(read, Images::formed(formed.as_ref()), &notes);
            read = next;
            let images_moved = match formed.as_mut() {
                Some(images) => keep_formed(images, &read.formed),
                None if read.pct_in_image && !pct => {
                    formed = Some(read.formed.iter().map(|alt| alt.start).collect());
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
        let text = self.settle_notes(Vec::new(), Images::Unknown).0;
        let mut lost: HashSet<usize> = pct_images(&text).collect();
        lost.retain(|image| !formed.contains(image));
        if lost.is_empty() {
            self.bufs.stacks = stacks;
            return narrowed;
        }
        let mut images = formed;
        images.extend(&lost);
        let mut read = self.settle_notes(text.out.toks, Images::Formed(&images)).0;
        for _ in 0..MAX_PASSES {
            if !keep_formed(&mut images, &read.formed) {
                break;
            }
            read = self.settle_notes(read.out.toks, Images::Formed(&images)).0;
        }
        if pct_images(&read).any(|image| lost.contains(&image)) {
            read.out
        } else {
            self.bufs.stacks = stacks;
            narrowed
        }
    }

    /// Settles the notes from the start for one set of images; returns whether the passes sufficed.
    /// `cut_labels` are those of every pass.
    fn settle_notes(&mut self, toks: Vec<Tok<'a>>, images: Images<'_>) -> (Read<'a>, bool) {
        let mut notes = Notes::default();
        let (mut read, pass) = scan_pass(self.c, self.env, toks, self.bufs, self.known, images, &notes);
        let mut moved = notes.narrow(pass, &self.c.text, true);
        for _ in 0..MAX_PASSES {
            if !moved {
                break;
            }
            let mut cut_labels = std::mem::take(&mut read.cut_labels);
            let (next, pass) = self.again(read, images, &notes);
            read = next;
            read.cut_labels.append(&mut cut_labels);
            moved = notes.narrow(pass, &self.c.text, true);
        }
        (read, !moved)
    }

    /// One more pass; what an earlier one met of the depth cap stays known.
    fn again(
        &mut self,
        mut read: Read<'a>,
        images: Images<'_>,
        notes: &Notes,
    ) -> (Read<'a>, PassNotes) {
        self.bufs.comments = std::mem::take(&mut read.out.comments);
        let capped = read.capped_image;
        let (mut next, pass) =
            scan_pass(self.c, self.env, read.out.toks, self.bufs, self.known, images, notes);
        next.capped_image |= capped;
        (next, pass)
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
fn keep_formed(images: &mut HashSet<usize>, formed: &[Range<usize>]) -> bool {
    let before = images.len();
    let formed: HashSet<usize> = formed.iter().map(|alt| alt.start).collect();
    images.retain(|start| formed.contains(start));
    images.len() != before
}

/// The first `%%` kept as alt source where no image formed, not counting a refused one that closes
/// at another `]` once the `%%` before it is a comment. The images stand in the order of their
/// ends, the marks in source order.
fn first_misread(read: &Read<'_>, refused: &HashSet<usize>) -> Option<usize> {
    let alts = read.formed.iter().rev();
    let mut alts = alts.filter(|alt| !refused.contains(&alt.start)).peekable();
    let mut start = usize::MAX;
    let mut misread = None;
    for &at in read.kept.iter().rev() {
        while let Some(alt) = alts.next_if(|alt| alt.end > at) {
            start = start.min(alt.start);
        }
        if at < start {
            misread = Some(at);
        }
    }
    misread
}
