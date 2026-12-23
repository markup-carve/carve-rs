//! Which image openers keep a `%%` behind them as alt text (C2-I-024, C2-I-074).
//!
//! Whether an image forms shows only behind its alt text. Each read keeps a `%%` in every open
//! image not refused so far; the first one kept where no image formed shows which openers to
//! refuse, since up to there the read is right.
use super::scan::probe::Probed;
use std::collections::HashSet;
use std::ops::Range;

/// Openers that hide one another take a read each. A content may read this many bytes again, or
/// `EXACT_READS` times its length, so the cost stays linear in a document of many contents.
const FREE_BYTES: usize = 1 << 14;
const EXACT_READS: usize = 8;
const NARROW_READS: usize = 8;
const BROAD_READS: usize = 8;
/// How many openers in front of a `](` may be the one it closes.
const SPARED: usize = 8;

/// How the reads of one content go on while each shows an opener to refuse.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Stage {
    /// Each read refuses the openers up to where it is right.
    #[default]
    Exact,
    /// One read takes every `%%` but those in `formed_exactly` as a comment, so that no comment
    /// hides an opener. The openers that form no image are refused by it.
    Reveal,
    /// As `Exact`, for the openers that are left.
    Narrow,
    /// Each read refuses every opener that formed no image.
    Broad,
    /// Only the settled images keep a `%%`.
    Settled,
    /// Only the images in `formed_exactly` keep a `%%`.
    Confirmed,
    /// Every `%%` is a comment, which ends the reads.
    Ended,
}

/// What one pass read of the images. An image is known by the start of its alt text.
#[derive(Default)]
pub(super) struct AltRead {
    /// The `![` that opened a bracket.
    pub(super) openers: Vec<Opener>,
    /// Each `%%` kept as alt text, in source order.
    pub(super) kept: Vec<Kept>,
    /// The alt texts of the images that formed, in the order of their ends.
    pub(super) formed: Vec<Range<usize>>,
    /// Whether an opener met the depth cap (C2-I-118).
    pub(super) capped: bool,
}

#[derive(Clone, Copy)]
pub(super) struct Opener {
    /// The start of the alt text.
    pub(super) start: usize,
    /// How many constructs were open in front of it.
    pub(super) depth: usize,
}

pub(super) struct Kept {
    pub(super) at: usize,
    pub(super) in_label: bool,
}

#[derive(Default)]
pub(super) struct AltImages {
    /// Whether the document defines links, without which a shortcut reference forms no image.
    shortcuts: bool,
    stage: Stage,
    /// The reads of the stage so far.
    reads: usize,
    refused: HashSet<usize>,
    /// The images that formed where an exact read was right.
    formed_exactly: HashSet<usize>,
    /// The images that formed in the last read behind the exact ones.
    settled: HashSet<usize>,
}

impl AltImages {
    pub(super) fn new(shortcuts: bool) -> Self {
        Self {
            shortcuts,
            ..Self::default()
        }
    }

    /// Whether the open image at `start` keeps a `%%`.
    pub(super) fn keeps(&self, start: usize) -> bool {
        match self.stage {
            Stage::Exact | Stage::Narrow | Stage::Broad => !self.refused.contains(&start),
            Stage::Reveal | Stage::Confirmed => self.formed_exactly.contains(&start),
            Stage::Settled => self.settled.contains(&start) || self.formed_exactly.contains(&start),
            Stage::Ended => false,
        }
    }

    /// Whether the last read was to show every opener, for `refuse_probed`.
    pub(super) fn reveals(&self) -> bool {
        self.stage == Stage::Reveal
    }

    /// Refuses the openers of a read that hid none by what `probed` settled of them.
    pub(super) fn refuse_probed(&mut self, read: &AltRead, probed: &Probed, text: &str) {
        let closable = if probed.undecided.is_empty() {
            HashSet::new()
        } else {
            closable(read, text, self.shortcuts)
        };
        self.refuse_all(read, |start| {
            !probed.unformed.contains(&start)
                && (closable.contains(&start) || !probed.undecided.contains(&start))
        });
        self.next(Stage::Narrow);
    }

    /// Refuses the openers that form no image in `read`; returns whether `text` is to be read again.
    pub(super) fn refuse(&mut self, read: &AltRead, text: &str) -> bool {
        let Some(right) = self.right_end(read, text) else {
            return false;
        };
        self.reads += 1;
        let formed: HashSet<usize> = starts(read).collect();
        match self.stage {
            Stage::Exact => {
                let exact = read.formed.iter().filter(|alt| alt.end < right);
                self.formed_exactly.extend(exact.map(|alt| alt.start));
                self.refuse_all(read, |start| start > right || formed.contains(&start));
                if self.reads >= EXACT_READS.max(FREE_BYTES / text.len().max(1)) {
                    self.next(Stage::Reveal);
                }
            }
            Stage::Narrow => {
                self.refuse_all(read, |start| start > right || formed.contains(&start));
                if self.reads >= NARROW_READS {
                    self.next(Stage::Broad);
                }
            }
            Stage::Broad => {
                self.refuse_all(read, |start| formed.contains(&start));
                if self.reads >= BROAD_READS {
                    self.settled = formed.difference(&self.refused).copied().collect();
                    self.next(Stage::Settled);
                }
            }
            Stage::Settled => self.next(Stage::Confirmed),
            Stage::Reveal | Stage::Confirmed | Stage::Ended => self.next(Stage::Ended),
        }
        true
    }

    fn next(&mut self, stage: Stage) {
        self.stage = stage;
        self.reads = 0;
    }

    /// Refuses the openers of `read` that `spared` does not hold for.
    fn refuse_all(&mut self, read: &AltRead, spared: impl Fn(usize) -> bool) {
        let exact = &self.formed_exactly;
        let openers = read.openers.iter().map(|opener| opener.start);
        self.refused
            .extend(openers.filter(|&start| !spared(start) && !exact.contains(&start)));
    }

    /// Up to where `read` is right, or `None` when all of it is: the first `%%` kept where no image
    /// formed that is a comment with more than text in it, or else the last one kept so.
    fn right_end(&self, read: &AltRead, text: &str) -> Option<usize> {
        let mut right = None;
        let mut line_end = 0;
        for kept in self.misread(read) {
            right = Some(kept.at);
            if kept.in_label {
                break;
            }
            if kept.at < line_end {
                continue;
            }
            match super::scan::comment_text_end(text, kept.at) {
                Some(end) => line_end = end,
                None => break,
            }
        }
        right
    }

    /// Each `%%` that was kept where no image formed, in source order. A refused opener may still
    /// form one, at another `]` once a `%%` is a comment; that one keeps none.
    fn misread<'r>(&self, read: &'r AltRead) -> impl Iterator<Item = &'r Kept> {
        let alts = read.formed.iter().rev();
        let mut alts = alts.filter(|alt| self.keeps(alt.start)).peekable();
        let mut outermost = usize::MAX;
        let mut misread = Vec::new();
        for kept in read.kept.iter().rev() {
            while let Some(alt) = alts.next_if(|alt| alt.end > kept.at) {
                outermost = outermost.min(alt.start);
            }
            if kept.at < outermost {
                misread.push(kept);
            }
        }
        misread.into_iter().rev()
    }
}

/// The openers that a `](` or `][` may close, and with `shortcuts` also those whose own bracket
/// closes.
fn closable(read: &AltRead, text: &str, shortcuts: bool) -> HashSet<usize> {
    let bytes = text.as_bytes();
    let mut before = 0;
    let mut open = Vec::new();
    let mut closable = HashSet::new();
    for (at, bracket) in text.match_indices(['[', ']']) {
        let escapes = bytes.iter().take(at).rev().take_while(|&&b| b == b'\\');
        let escaped = escapes.count() % 2 == 1;
        if bracket == "[" {
            let opener = read.openers.get(before);
            let image = opener.is_some_and(|opener| opener.start == at + 1);
            before += usize::from(image);
            if !escaped {
                open.push(image.then_some(at + 1));
            }
            continue;
        }
        if matches!(bytes.get(at + 1), Some(b'(' | b'[')) && !closes_plain_link(text, at) {
            let openers = read.openers.get(before.saturating_sub(SPARED)..before);
            closable.extend(openers.into_iter().flatten().map(|opener| opener.start));
            closable.extend(open.iter().rev().take(SPARED).flatten());
        }
        if !escaped {
            closable.extend(open.pop().flatten().filter(|_| shortcuts));
        }
    }
    closable
}

/// Whether the `]` at `at` can close only the `[` of a link: nothing between them hides either.
fn closes_plain_link(text: &str, at: usize) -> bool {
    let plain = |c: char| c.is_alphanumeric() || c == ' ';
    let before = text.get(..at).unwrap_or_default().trim_end_matches(plain);
    let before = before.strip_suffix('[');
    before.is_some_and(|before| !before.ends_with(['\\', '!']))
}

fn starts(read: &AltRead) -> impl Iterator<Item = usize> {
    read.formed.iter().map(|alt| alt.start)
}
