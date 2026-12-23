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
/// Past the exact reads, each of these also refuses the openers that a comment before them may have
/// changed. The first half of them spares those that a later `](` or `][` may close.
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
    /// The images that formed in some pass of the first later read, notes settled or not; `None`
    /// behind that read.
    formed: Option<HashSet<usize>>,
    /// Every `%%` is a comment.
    ended: bool,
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
        !self.refused.contains(&start) && !self.later.as_ref().is_some_and(|later| later.ended)
    }

    /// Whether the open image at `start` keeps a `%%` in a label.
    pub(super) fn keeps_in_label(&self, start: usize) -> bool {
        let later = self.later.as_ref();
        self.keeps(start) && later.is_none_or(|later| later.settled.contains(&start))
    }

    /// Notes the images of a pass that is read again for its notes.
    pub(super) fn earlier_pass(&mut self, read: &AltRead) {
        if let Some(formed) = self.later.as_mut().and_then(|later| later.formed.as_mut()) {
            formed.extend(starts(read));
        }
    }

    /// Refuses the openers that form no image in `read`; returns whether `text` is to be read again.
    pub(super) fn refuse(&mut self, read: &AltRead, text: &str) -> bool {
        let Some(right) = self.right_end(read, text) else {
            return false;
        };
        let mut formed: HashSet<usize> = starts(read).collect();
        let exact_reads = EXACT_READS.max(FREE_BYTES / text.len().max(1));
        let last_read = exact_reads + BROAD_READS;
        let mut spared = HashSet::new();
        if let Some(later) = &mut self.later {
            later.settled.retain(|start| formed.contains(start));
            later.ended = self.reads >= last_read + LATER_READS;
            formed.extend(later.formed.take().unwrap_or_default());
        } else if self.reads < exact_reads {
            spared.extend(read.openers.iter().filter(|start| **start > right));
        } else if self.reads < exact_reads + BROAD_READS / 2 {
            spared = closable(read, text);
            spared.retain(|start| *start > right);
        }
        let openers = read.openers.iter().copied();
        self.refused
            .extend(openers.filter(|start| !formed.contains(start) && !spared.contains(start)));
        self.reads += 1;
        if self.later.is_none() && self.reads >= last_read {
            self.later = Some(Later {
                settled: formed.difference(&self.refused).copied().collect(),
                formed: Some(HashSet::new()),
                ended: false,
            });
        }
        true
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

/// The openers that a `](` or `][` may close, each of these the last one before it that is left.
fn closable(read: &AltRead, text: &str) -> HashSet<usize> {
    let mut openers = read.openers.iter().copied().peekable();
    let mut open = Vec::new();
    let mut closable = HashSet::new();
    for (at, _) in text.match_indices(']') {
        while let Some(start) = openers.next_if(|start| *start <= at) {
            open.push(start);
        }
        if matches!(text.as_bytes().get(at + 1), Some(b'(' | b'[')) {
            closable.extend(open.pop());
        }
    }
    closable
}

fn starts(read: &AltRead) -> impl Iterator<Item = usize> {
    read.formed.iter().map(|alt| alt.start)
}
