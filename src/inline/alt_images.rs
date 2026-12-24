//! Which image openers keep a `%%` behind them as alt text (C2-I-024, C2-I-074).
//!
//! A `%%` is text while it stands in an image, else a comment. The leftmost one that stands in none
//! is settled first, since it takes the brackets behind it, and the content is read again.
use super::scan::probe::Probed;
use crate::hash::AddrSet;
use std::cell::OnceCell;
use std::collections::HashSet;
use std::ops::Range;

/// Openers that hide one another take a read each. A content may read this many bytes again, or
/// `EXACT_READS` times its length, so the cost stays linear in a document of many contents.
const FREE_BYTES: usize = 1 << 14;
const EXACT_READS: usize = 7;
const NARROW_READS: usize = 8;
const BROAD_READS: usize = 8;
/// How many openers in front of a `](` may be the one it closes.
const SPARED: usize = 8;

/// How the reads of one content go on while each shows an opener to refuse.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Stage {
    /// Each read settles the comments up to where it is right, and refuses no opener.
    #[default]
    Exact,
    /// One read takes every `%%` but those in `formed_exactly` as a comment, so that no comment
    /// hides an opener. The openers that form no image are refused by it.
    Reveal,
    /// Each read refuses the openers up to where it is right.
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
    /// Each `%%` kept as text; empty once `AltImages` took it over.
    pub(super) kept: Vec<Kept>,
    /// Each `%%` that cut a label, which is a comment behind it too.
    pub(super) cut: AddrSet<usize>,
    /// The first caret pair in an open note. The notes may turn it into a bracket (C2-I-089), and
    /// an opener in its label then opens an image.
    pub(super) caret_in_note: Option<usize>,
    /// Whether an opener with a kept `%%` behind it closes now: its image rests on its label.
    pub(super) closing: bool,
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
    /// How many caret pairs the read opened in front of it.
    pub(super) carets: usize,
}

#[derive(Clone, Copy)]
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
    /// The `%%` that the exact reads settled as comments.
    comments: AddrSet<usize>,
    /// The `%%` in front of the notes that do not settle that are alt text.
    text: AddrSet<usize>,
    /// What the passes of this read kept, as each settles the notes for the next.
    kept: Vec<Kept>,
    /// The first caret pair in an open note that a pass of this read met.
    caret_in_note: Option<usize>,
    /// The first `![` and the last `]` of the content.
    bounds: OnceCell<Option<(usize, usize)>>,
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

    /// Whether the `%%` at `at` is text for now, with an image that keeps one open or not. Where
    /// none is open, the notes may still show one.
    pub(super) fn keeps_percent(&self, at: usize, open: bool, read: &AltRead, text: &str) -> bool {
        if self.stage != Stage::Exact {
            return open || self.text.contains(&at);
        }
        if self.comments.contains(&at) {
            return false;
        }
        if read.closing {
            return true;
        }
        if read.cut.contains(&at) {
            return false;
        }
        let caret = self.caret_in_note.or(read.caret_in_note);
        open || caret.is_some_and(|caret| caret < at) && self.in_bounds(at, text)
    }

    fn in_bounds(&self, at: usize, text: &str) -> bool {
        let bounds = self.bounds.get_or_init(|| text.find("![").zip(text.rfind(']')));
        bounds.is_some_and(|(first, last)| first < at && at < last)
    }

    pub(super) fn start_read(&mut self) {
        self.caret_in_note = None;
        self.kept.clear();
    }

    pub(super) fn end_pass(&mut self, read: &mut AltRead) {
        self.caret_in_note = self.caret_in_note.or(read.caret_in_note);
        if self.stage != Stage::Exact {
            self.kept.clear();
        }
        self.kept.append(&mut read.kept);
    }

    /// Refuses the openers that form no image in `read`; returns whether `text` is to be read again.
    /// What stands behind a note at `unsettled` is not read right yet.
    pub(super) fn refuse(&mut self, read: &AltRead, text: &str, unsettled: Option<usize>) -> bool {
        let kept = self.take_kept();
        let misread = self.misread(read, &kept);
        let Some(right) = right_end(&misread, text) else {
            return false;
        };
        if let Some(from) = unsettled.filter(|&from| self.stage == Stage::Exact && from < right) {
            let exact = read.formed.iter().filter(|alt| alt.end < from);
            self.formed_exactly.extend(exact.map(|alt| alt.start));
            self.settled = starts(read).collect();
            let mut images = ImageSweep::new(read.formed.iter());
            let kept = kept.iter().rev().map(|kept| kept.at);
            self.text = kept.filter(|&at| images.covers(at) && at < from).collect();
            self.next(Stage::Settled);
            return true;
        }
        self.reads += 1;
        let formed: HashSet<usize> = starts(read).collect();
        match self.stage {
            Stage::Exact => {
                let places = misread.iter().map(|kept| kept.at);
                self.comments.extend(places.filter(|&at| at <= right));
                let exact = read.formed.iter().filter(|alt| alt.end < right);
                self.formed_exactly.extend(exact.map(|alt| alt.start));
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
        if !matches!(stage, Stage::Settled | Stage::Confirmed) {
            self.text.clear();
        }
    }

    /// Refuses the openers of `read` that `spared` does not hold for.
    fn refuse_all(&mut self, read: &AltRead, spared: impl Fn(usize) -> bool) {
        let exact = &self.formed_exactly;
        let openers = read.openers.iter().map(|opener| opener.start);
        self.refused
            .extend(openers.filter(|&start| !spared(start) && !exact.contains(&start)));
    }

    /// Each `%%` that some pass of the read kept, in source order.
    fn take_kept(&mut self) -> Vec<Kept> {
        let mut kept = std::mem::take(&mut self.kept);
        kept.sort_by_key(|kept| (kept.at, !kept.in_label));
        kept.dedup_by_key(|kept| kept.at);
        kept
    }

    /// Each of `kept` that stands in no image of `read`. A refused opener may still form one, at
    /// another `]` once a `%%` is a comment; that one keeps none.
    fn misread(&self, read: &AltRead, kept: &[Kept]) -> Vec<Kept> {
        if kept.is_empty() {
            return Vec::new();
        }
        let alts = read.formed.iter();
        let mut images = ImageSweep::new(alts.filter(|alt| self.keeps(alt.start)));
        let kept = kept.iter().rev().copied();
        let mut misread: Vec<Kept> = kept.filter(|kept| !images.covers(kept.at)).collect();
        misread.reverse();
        misread
    }
}

/// Up to where a read with these misread `%%` is right, or `None` when all of it is: the first one
/// that is a comment with more than text in it, or else the last one.
fn right_end(misread: &[Kept], text: &str) -> Option<usize> {
    let mut right = None;
    let mut line_end = 0;
    for kept in misread {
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

/// Tells which places stand in one of the images, for places asked from the last to the first.
struct ImageSweep<I: Iterator> {
    /// The alt texts, from the last end to the first.
    alts: std::iter::Peekable<I>,
    outermost: usize,
}

impl<'r, I: DoubleEndedIterator<Item = &'r Range<usize>>> ImageSweep<std::iter::Rev<I>> {
    fn new(alts: I) -> Self {
        Self {
            alts: alts.rev().peekable(),
            outermost: usize::MAX,
        }
    }
}

impl<'r, I: Iterator<Item = &'r Range<usize>>> ImageSweep<I> {
    fn covers(&mut self, at: usize) -> bool {
        while let Some(alt) = self.alts.next_if(|alt| alt.end > at) {
            self.outermost = self.outermost.min(alt.start);
        }
        at >= self.outermost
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
