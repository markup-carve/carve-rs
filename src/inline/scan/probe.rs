//! Which image openers form no image, each read from the opener on with every `%%` in it as alt
//! text that is not settled as a comment (C2-I-074). What stands in front of an opener changes the read only through the depth cap
//! and through the notes, so one read also settles the openers inside it.
use super::super::alt_images::{AltImages, Opener};
use super::{Bufs, Content, Env, Notes, Scanner};
use crate::Arena;
use std::collections::{HashMap, HashSet};

/// The work all probes of a content may take, in bytes of text: this many, or `WORK_PER_BYTE` times
/// its length, so the cost stays linear in a document of many contents.
const FREE_WORK: usize = 1 << 14;
const WORK_PER_BYTE: usize = 8;
/// A token costs a step, a byte an atom passes over far less.
const STEP_WORK: usize = 8;
const BYTES_PER_WORK: usize = 64;
/// Probes share an arena until it holds this many bytes, or `DRAFT_PER_BYTE` times the content.
const DRAFT_BYTES: usize = 1 << 16;
const DRAFT_PER_BYTE: usize = 4;

/// What a probe read of an opener.
#[derive(Clone, Copy)]
struct Outcome {
    /// Whether it forms no image, also at a closer behind the one that closed it: a comment may
    /// take that one.
    unformed: bool,
    depth: usize,
    /// Whether an opener met the depth cap in that probe.
    capped: bool,
    /// Whether the probe opened a caret pair in front of the opener. It may stand in a comment,
    /// and a note there would turn the caret pairs behind it into brackets (C2-I-089).
    behind_caret: bool,
}

impl Outcome {
    /// Whether the opener reads the same in a probe of its own at `depth` (C2-I-118).
    fn holds_at(self, depth: usize) -> bool {
        !self.behind_caret && (depth == self.depth || !self.capped && depth < self.depth)
    }
}

pub(in crate::inline) fn unformed(
    c: &Content<'_, '_>,
    env: &Env<'_, '_>,
    bufs: &mut Bufs,
    images: &AltImages,
    openers: &[Opener],
) -> HashSet<usize> {
    let text = c.text.as_str();
    let mut probes = Probes {
        c,
        env,
        bufs,
        images,
        work: FREE_WORK.max(WORK_PER_BYTE * text.len()),
        last_closer: last_closer(text, !env.link_keys.is_empty()),
    };
    // C2-I-089: whether a note in the image is one, stands in another or is text shows only once
    // the notes settle, so such an opener may form none in any reading. The last reading takes a
    // probe per opener behind a note; what its work does not reach goes by the two others.
    let (open, settled) = (Notes::default(), Notes::all_text(text));
    let mut left = openers.to_vec();
    for (notes, demote_until, unread) in [
        (&open, text.len(), false),
        (&settled, 0, false),
        (&open, 0, true),
    ] {
        left = probes.read(&left, notes, demote_until, unread);
    }
    left.into_iter().map(|opener| opener.start).collect()
}

/// The probes of one content.
struct Probes<'r, 'e, 'a> {
    c: &'r Content<'e, 'a>,
    env: &'r Env<'e, 'a>,
    bufs: &'r mut Bufs,
    images: &'r AltImages,
    work: usize,
    last_closer: Option<usize>,
}

/// The last bracket that may close an image; with `shortcuts` each may.
fn last_closer(text: &str, shortcuts: bool) -> Option<usize> {
    if shortcuts {
        return text.rfind(']');
    }
    text.rfind("](").max(text.rfind("]["))
}

impl Probes<'_, '_, '_> {
    /// The openers that form no image in one reading of the notes. The depth in front of an opener
    /// is that of a read that hides brackets in comments, so what met the cap is left out.
    /// `unread` tells whether those count that the work did not reach.
    fn read(
        &mut self,
        openers: &[Opener],
        notes: &Notes,
        demote_until: usize,
        unread: bool,
    ) -> Vec<Opener> {
        let full = DRAFT_BYTES.max(DRAFT_PER_BYTE * self.c.text.len());
        let mut outcomes = HashMap::new();
        let mut unformed = Vec::new();
        let mut left = openers.iter().copied().peekable();
        while left.peek().is_some() {
            let arena = Arena::new();
            let full = full + arena.allocated_bytes();
            let draft = self.c.in_arena(&arena);
            let mut prober = Prober {
                scanner: Scanner::new(&draft, self.env, Vec::new(), self.bufs, self.images, notes),
                demote_until,
                outcomes: &mut outcomes,
                work: self.work,
                last_closer: self.last_closer,
            };
            while arena.allocated_bytes() <= full
                && let Some(opener) = left.next()
            {
                let outcome = prober.outcome(opener);
                if outcome.map_or(unread, |outcome| outcome.unformed && !outcome.capped) {
                    unformed.push(opener);
                }
            }
            self.work = prober.work;
            prober.scanner.hand_back(self.bufs);
        }
        unformed
    }
}

/// The probes of one reading.
struct Prober<'o, 'r, 'e, 'a> {
    scanner: Scanner<'r, 'e, 'a>,
    /// Caret pairs before this offset open nothing.
    demote_until: usize,
    outcomes: &'o mut HashMap<usize, Outcome>,
    work: usize,
    last_closer: Option<usize>,
}

impl Prober<'_, '_, '_, '_> {
    /// What the opener reads as, or `None` when the work ran out before it was read.
    fn outcome(&mut self, opener: Opener) -> Option<Outcome> {
        let known = self.outcomes.get(&opener.start);
        if !known.is_some_and(|outcome| outcome.holds_at(opener.depth)) {
            if self.work == 0 {
                return None;
            }
            self.read_from(opener);
        }
        self.outcomes.get(&opener.start).copied()
    }

    /// Reads until the bracket of `opener` closes, or to the end of the content.
    fn read_from(&mut self, opener: Opener) {
        let scanner = &mut self.scanner;
        let bang = opener.start - 2;
        scanner.restart(bang, opener.depth, self.demote_until);
        let mut steps = 0;
        while scanner.advance() {
            steps += 1;
            if scanner.brackets.is_empty() {
                break;
            }
        }
        let passed = scanner.i.saturating_sub(bang);
        self.work = self.work.saturating_sub(steps * STEP_WORK + passed / BYTES_PER_WORK);
        let read = std::mem::take(&mut scanner.alts);
        // Those that a bracket closes, but for the ones without an image or a closer behind it.
        let formed: HashSet<usize> = read.formed.iter().map(|alt| alt.start).collect();
        let last_closer = self.last_closer;
        let closed = read.closed.iter();
        let kept: HashSet<usize> = closed
            .filter(|&&(start, at)| formed.contains(&start) || last_closer.is_some_and(|c| c > at))
            .map(|&(start, _)| start)
            .collect();
        self.outcomes.extend(read.openers.iter().map(|opener| {
            let outcome = Outcome {
                unformed: !kept.contains(&opener.start),
                depth: opener.depth,
                capped: read.capped.is_some(),
                behind_caret: opener.carets > 0,
            };
            (opener.start, outcome)
        }));
    }
}
