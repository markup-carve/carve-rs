//! Which image openers form no image, each read from the opener on with every `%%` in it as alt
//! text (C2-I-074). What stands in front of an opener changes the read only through the depth cap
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

/// The openers the probes settled.
#[derive(Default)]
pub(in crate::inline) struct Probed {
    pub(in crate::inline) unformed: HashSet<usize>,
    /// The openers whose reading may change with the notes or the depth in front of them, and
    /// those that were left when the work ran out.
    pub(in crate::inline) undecided: HashSet<usize>,
}

/// What became of an opener in a probe.
#[derive(Clone, Copy, PartialEq, Eq)]
enum End {
    Image,
    /// A bracket closed it, but it formed no image.
    Closed,
    /// No bracket closed it.
    Open,
}

/// What a probe read of an opener.
#[derive(Clone, Copy)]
struct Outcome {
    end: End,
    depth: usize,
    /// Whether an opener met the depth cap in that probe.
    capped: bool,
    /// Whether the probe read a caret pair, so that the notes may change what it read.
    carets: bool,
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

pub(in crate::inline) fn probe(
    c: &Content<'_, '_>,
    env: &Env<'_, '_>,
    bufs: &mut Bufs,
    openers: &[Opener],
) -> Probed {
    let text = c.text.as_str();
    let mut probes = Probes {
        c,
        env,
        bufs,
        work: FREE_WORK.max(WORK_PER_BYTE * text.len()),
        probed: Probed::default(),
    };
    let open = Notes::default();
    let mut left = Vec::new();
    for (opener, outcome) in probes.read(openers, &open, 0) {
        if !outcome.carets {
            probes.probed.unformed.insert(opener.start);
        } else if outcome.end == End::Open {
            left.push(opener);
        } else {
            probes.probed.undecided.insert(opener.start);
        }
    }
    // C2-I-089: whether a note in the image is one, stands in another or is text shows only once
    // the notes settle. Such an opener forms no image when no bracket closes it in any reading.
    let settled = Notes::all_text(text);
    for (notes, demote_until) in [(&open, text.len()), (&settled, 0)] {
        let read = probes.read(&left, notes, demote_until);
        let (open, closed): (Vec<_>, Vec<_>) =
            read.into_iter().partition(|(_, outcome)| outcome.end == End::Open);
        let closed = closed.into_iter().map(|(opener, _)| opener.start);
        probes.probed.undecided.extend(closed);
        left = open.into_iter().map(|(opener, _)| opener).collect();
    }
    let mut probed = probes.probed;
    probed.unformed.extend(left.iter().map(|opener| opener.start));
    probed
}

/// The probes of one content.
struct Probes<'r, 'e, 'a> {
    c: &'r Content<'e, 'a>,
    env: &'r Env<'e, 'a>,
    bufs: &'r mut Bufs,
    work: usize,
    probed: Probed,
}

impl Probes<'_, '_, '_> {
    /// The openers that form no image in one reading of the notes. The depth in front of an opener
    /// is that of a read that hides brackets in comments, so what met the cap stays undecided.
    fn read(
        &mut self,
        openers: &[Opener],
        notes: &Notes,
        demote_until: usize,
    ) -> Vec<(Opener, Outcome)> {
        let full = DRAFT_BYTES.max(DRAFT_PER_BYTE * self.c.text.len());
        let mut outcomes = HashMap::new();
        let mut unformed = Vec::new();
        let mut left = openers.iter().copied().peekable();
        while left.peek().is_some() {
            let arena = Arena::new();
            let full = full + arena.allocated_bytes();
            let draft = self.c.in_arena(&arena);
            let images = AltImages::default();
            let mut prober = Prober {
                scanner: Scanner::new(&draft, self.env, Vec::new(), self.bufs, &images, notes),
                demote_until,
                outcomes: &mut outcomes,
                work: self.work,
            };
            while arena.allocated_bytes() <= full
                && let Some(opener) = left.next()
            {
                match prober.outcome(opener) {
                    Some(outcome) if outcome.end == End::Image => {}
                    Some(outcome) if !outcome.capped => unformed.push((opener, outcome)),
                    _ => {
                        self.probed.undecided.insert(opener.start);
                    }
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
        let formed: HashSet<usize> = read.formed.iter().map(|alt| alt.start).collect();
        let open: HashSet<usize> = scanner.brackets.iter().map(|bracket| bracket.inner).collect();
        let carets = scanner.carets > 0;
        self.outcomes.extend(read.openers.iter().map(|opener| {
            let end = if formed.contains(&opener.start) {
                End::Image
            } else if open.contains(&opener.start) {
                End::Open
            } else {
                End::Closed
            };
            let outcome = Outcome {
                end,
                depth: opener.depth,
                capped: read.capped,
                carets,
                behind_caret: opener.carets > 0,
            };
            (opener.start, outcome)
        }));
    }
}
