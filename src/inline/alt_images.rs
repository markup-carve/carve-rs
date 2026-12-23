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
/// Past the exact reads, each of these refuses every opener that formed no image, also one that a
/// comment before it may have changed.
const BROAD_READS: usize = 8;
/// Past the broad reads; every `%%` is a comment after them, which ends the reads.
const LATER_READS: usize = 8;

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

/// Past the broad reads a `%%` cuts every label but those in the settled images, so that no other
/// label hides an opener.
struct Later {
    /// Images that formed in the last broad read and in each read since.
    settled: HashSet<usize>,
    /// The only other openers that may still form an image; `None` in the first later read.
    allowed: Option<HashSet<usize>>,
    /// The images that formed in some pass of the first later read, notes settled or not.
    formed: HashSet<usize>,
}

#[derive(Default)]
pub(super) struct AltImages {
    refused: HashSet<usize>,
    later: Option<Later>,
    reads: usize,
}

impl AltImages {
    /// Whether the open image at `start` keeps a `%%`.
    pub(super) fn keeps(&self, start: usize) -> bool {
        self.later.as_ref().map_or_else(
            || !self.refused.contains(&start),
            |later| {
                let allowed = later.allowed.as_ref();
                later.settled.contains(&start)
                    || !self.refused.contains(&start) && allowed.is_none_or(|a| a.contains(&start))
            },
        )
    }

    /// Whether the open image at `start` keeps a `%%` in a label.
    pub(super) fn keeps_in_label(&self, start: usize) -> bool {
        self.later.as_ref().map_or_else(
            || !self.refused.contains(&start),
            |later| later.settled.contains(&start),
        )
    }

    /// Notes the images of a pass that is read again for its notes.
    pub(super) fn earlier_pass(&mut self, read: &AltRead) {
        if let Some(later) = self.later.as_mut().filter(|later| later.allowed.is_none()) {
            later.formed.extend(starts(read));
        }
    }

    /// Refuses the openers that form no image in `read`; returns whether `text` is to be read again.
    pub(super) fn refuse(&mut self, read: &AltRead, text: &str) -> bool {
        let Some(right) = self.right_end(read, text) else {
            return false;
        };
        let formed: HashSet<usize> = starts(read).collect();
        let exact_reads = EXACT_READS.max(FREE_BYTES / text.len().max(1));
        if self.later.is_none() {
            let right = if self.reads < exact_reads { right } else { usize::MAX };
            let openers = read.openers.iter().copied();
            self.refused
                .extend(openers.filter(|start| *start <= right && !formed.contains(start)));
        }
        self.reads += 1;
        self.bound(&formed, exact_reads + BROAD_READS);
        true
    }

    /// Ends the exact and the broad reads, and then all of them, when the content took too many.
    fn bound(&mut self, formed: &HashSet<usize>, reads: usize) {
        match &mut self.later {
            None if self.reads >= reads => {
                self.later = Some(Later {
                    settled: formed.difference(&self.refused).copied().collect(),
                    allowed: None,
                    formed: HashSet::new(),
                });
            }
            None => {}
            Some(later) if self.reads > reads + LATER_READS => {
                later.settled.clear();
                later.allowed = Some(HashSet::new());
            }
            Some(later) => later.narrow(formed),
        }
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

impl Later {
    fn narrow(&mut self, formed: &HashSet<usize>) {
        self.settled.retain(|start| formed.contains(start));
        if let Some(allowed) = &mut self.allowed {
            allowed.retain(|start| formed.contains(start));
        } else {
            self.formed.extend(formed);
            self.allowed = Some(std::mem::take(&mut self.formed));
        }
    }
}

fn starts(read: &AltRead) -> impl Iterator<Item = usize> {
    read.formed.iter().map(|alt| alt.start)
}
