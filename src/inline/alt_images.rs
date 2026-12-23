//! Which image openers keep a `%%` behind them as alt text (C2-I-024, C2-I-074).
//!
//! Whether an image forms shows only behind its alt text. Each read keeps a `%%` in every open
//! image not refused so far; the first one kept where no image formed shows which openers to
//! refuse, since up to there the read is right.
use std::collections::HashSet;
use std::ops::Range;

/// Openers that hide one another take a read each. A content may read this many bytes again, or
/// `EXACT_READS` times its length, so the cost stays linear in a document of many contents.
const FREE_BYTES: usize = 1 << 14;
const EXACT_READS: usize = 8;
const NARROW_READS: usize = 8;
const LATER_READS: usize = 8;

/// How the reads of one content go on while each shows an opener to refuse.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Stage {
    /// Each read refuses the openers up to where it is right.
    #[default]
    Exact,
    /// One read takes every `%%` but those in `formed_exactly` as a comment, so that no comment
    /// hides an opener. The openers that nothing can close are refused by it.
    Reveal,
    /// As `Exact`, for the openers that are left.
    Narrow,
    /// A `%%` cuts every label but those in the settled images, so that no other label hides an
    /// opener, and each read refuses every opener that formed no image.
    Later,
    /// Only the settled images keep a `%%`.
    Settled,
    /// Every `%%` is a comment, which ends the reads.
    Ended,
}

/// What one pass read of the images. An image is known by the start of its alt text.
#[derive(Default)]
pub(super) struct AltRead {
    /// The `![` that opened a bracket.
    pub(super) openers: Vec<usize>,
    /// Each `%%` kept as alt text, in source order.
    pub(super) kept: Vec<Kept>,
    /// The alt texts of the images that formed, in the order of their ends.
    pub(super) formed: Vec<Range<usize>>,
}

pub(super) struct Kept {
    pub(super) at: usize,
    pub(super) in_label: bool,
}

#[derive(Default)]
pub(super) struct AltImages {
    stage: Stage,
    /// The reads of the stage so far.
    reads: usize,
    refused: HashSet<usize>,
    /// The images that formed where an exact read was right.
    formed_exactly: HashSet<usize>,
    /// The images that formed in the last narrow read and in each read since.
    settled: HashSet<usize>,
    /// The images that formed in some pass of the first later read, notes settled or not.
    formed_early: HashSet<usize>,
}

impl AltImages {
    /// Whether the open image at `start` keeps a `%%`.
    pub(super) fn keeps(&self, start: usize) -> bool {
        match self.stage {
            Stage::Exact | Stage::Narrow | Stage::Later => !self.refused.contains(&start),
            Stage::Reveal => self.formed_exactly.contains(&start),
            Stage::Settled => self.is_settled(start),
            Stage::Ended => false,
        }
    }

    /// Whether the open image at `start` keeps a `%%` in a label.
    pub(super) fn keeps_in_label(&self, start: usize) -> bool {
        self.keeps(start) && (self.stage != Stage::Later || self.is_settled(start))
    }

    fn is_settled(&self, start: usize) -> bool {
        self.settled.contains(&start) || self.formed_exactly.contains(&start)
    }

    /// Notes the images of a pass that is read again for its notes.
    pub(super) fn earlier_pass(&mut self, read: &AltRead) {
        if self.stage == Stage::Later && self.reads == 0 {
            self.formed_early.extend(starts(read));
        }
    }

    /// Refuses the openers that form no image in `read`; returns whether `text` is to be read again.
    pub(super) fn refuse(&mut self, read: &AltRead, text: &str) -> bool {
        if self.stage == Stage::Reveal {
            let closable = closable(read, text);
            self.refuse_all(read, |start| closable.contains(&start));
            self.next(Stage::Narrow);
            return true;
        }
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
                    self.settled = formed.difference(&self.refused).copied().collect();
                    self.next(Stage::Later);
                }
            }
            Stage::Later => {
                self.settled.retain(|start| formed.contains(start));
                let early = std::mem::take(&mut self.formed_early);
                self.refuse_all(read, |start| formed.contains(&start) || early.contains(&start));
                if self.reads >= LATER_READS {
                    self.next(Stage::Settled);
                }
            }
            Stage::Reveal | Stage::Settled | Stage::Ended => self.next(Stage::Ended),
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
        let openers = read.openers.iter().copied();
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

/// The openers that a `](` or `][` may close: for each of these the innermost open one before it.
fn closable(read: &AltRead, text: &str) -> HashSet<usize> {
    let openers: HashSet<usize> = read.openers.iter().copied().collect();
    let mut depth = 0usize;
    // The open ones among them, each with the brackets open around it.
    let mut open: Vec<(usize, usize)> = Vec::new();
    let mut closable = HashSet::new();
    for (at, bracket) in text.match_indices(['[', ']']) {
        if bracket == "[" {
            if openers.contains(&(at + 1)) {
                open.push((at + 1, depth));
            }
            depth += 1;
            continue;
        }
        if matches!(text.as_bytes().get(at + 1), Some(b'(' | b'[')) {
            closable.extend(open.last().map(|&(start, _)| start));
        }
        depth = depth.saturating_sub(1);
        open.pop_if(|&mut (_, around)| around == depth);
    }
    closable
}

fn starts(read: &AltRead) -> impl Iterator<Item = usize> {
    read.formed.iter().map(|alt| alt.start)
}
