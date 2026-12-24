//! Which image openers keep a `%%` behind them as alt text (C2-I-024, C2-I-074).
//!
//! Whether an image forms shows only behind its alt text. Each read keeps a `%%` in every open
//! image not refused so far; the first one kept where no image formed shows which openers to
//! refuse, since up to there the read is right.
use super::scan::probe::Probed;
use crate::hash::{AddrMap, AddrSet};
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
    /// Each `%%` kept as alt text, in source order; empty once `AltImages` took it over.
    pub(super) kept: Vec<Kept>,
    /// The places of the labels that a `%%` cut.
    pub(super) cut_labels: Vec<usize>,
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
    /// Two bytes before the label the `%%` would cut, where no `%%` can stand, or else `at`. A `%%`
    /// that is a comment in one label may still be alt text outside it.
    pub(super) place: usize,
    /// The outermost open image that kept it.
    pub(super) image: usize,
}

impl Kept {
    pub(super) fn plain(at: usize, image: Option<usize>) -> Self {
        Self {
            at,
            place: at,
            image: image.unwrap_or(usize::MAX),
        }
    }

    pub(super) fn in_label(at: usize, label: usize, image: Option<usize>) -> Self {
        Self {
            place: label.saturating_sub(2),
            ..Self::plain(at, image)
        }
    }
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
    /// What the passes of this read kept, by place. What an early pass read of the notes rests on it too.
    kept: Vec<Kept>,
    /// The passes of this read so far.
    passes: usize,
    /// The labels that some pass of this read cut.
    cut_labels: AddrSet<usize>,
    /// The `%%` that every pass of this read kept, in source order.
    always_kept: Vec<usize>,
    /// The `%%` that are text in every pass of an exact read, whichever images are open there
    /// (C2-I-074), with the outermost image that kept each. They cut a label in front of it.
    text: AddrMap<usize, usize>,
    /// The places of the `%%` that the exact reads showed to be comments.
    comments: AddrSet<usize>,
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

    /// Whether a `%%` is alt text, by the open image it names or by an earlier pass.
    pub(super) fn keeps_percent(&self, kept: &mut Kept) -> bool {
        if self.comments.contains(&kept.place) {
            return false;
        }
        let open = kept.image != usize::MAX;
        let image = self.text.get(&kept.at).copied().unwrap_or(usize::MAX);
        kept.image = kept.image.min(image);
        open || (image != usize::MAX && (kept.place == kept.at || image <= kept.place))
    }

    /// Whether a read showed that the `%%` cuts the label.
    pub(super) fn is_comment(&self, kept: Kept) -> bool {
        self.comments.contains(&kept.place)
    }

    pub(super) fn start_read(&mut self) {
        self.kept.clear();
        self.cut_labels.clear();
        self.passes = 0;
        if self.stage == Stage::Exact {
            self.text.clear();
        }
    }

    /// Takes over what a pass kept: each `%%` up to the last one in an image is text from here on.
    /// Returns whether an earlier pass of the read took one of them as a comment.
    pub(super) fn settle_kept(&mut self, read: &mut AltRead) -> bool {
        if self.stage != Stage::Exact {
            self.kept = std::mem::take(&mut read.kept);
            return false;
        }
        let mut misread = false;
        let mut always = Ascending::new(self.always_kept.iter().copied());
        for kept in Self::shown(read) {
            let before = self.text.insert(kept.at, kept.image);
            let comment = !always.holds(kept.at) && before.is_none() && self.passes > 0;
            misread |= comment || self.cut_labels.contains(&kept.place);
        }
        self.narrow_always_kept(read);
        self.cut_labels.extend(read.cut_labels.iter());
        self.passes += 1;
        self.add_kept(std::mem::take(&mut read.kept));
        misread
    }

    fn narrow_always_kept(&mut self, read: &AltRead) {
        let now = read.kept.iter().map(|kept| kept.at);
        if self.passes == 0 {
            self.always_kept.clear();
            self.always_kept.extend(now);
        } else {
            let mut now = Ascending::new(now);
            self.always_kept.retain(|&at| now.holds(at));
        }
    }

    /// Most passes keep what the one before kept, so only the others cost a sort.
    fn add_kept(&mut self, mut now: Vec<Kept>) {
        if self.kept.is_empty() {
            self.kept = now;
            return;
        }
        let mut places = Ascending::new(self.kept.iter().map(|kept| kept.place));
        now.retain(|kept| !places.holds(kept.place));
        if !now.is_empty() {
            self.kept.append(&mut now);
            self.kept.sort_by_key(|kept| kept.place);
        }
    }

    /// What `read` kept up to the last `%%` in an image.
    fn shown(read: &AltRead) -> &[Kept] {
        if read.kept.is_empty() {
            return &[];
        }
        let mut images = ImageSweep::new(read.formed.iter());
        let last = read.kept.iter().rposition(|kept| images.covers(kept.place));
        last.and_then(|last| read.kept.get(..=last)).unwrap_or(&[])
    }

    /// Refuses the openers that form no image in `read`; returns whether `text` is to be read again.
    /// What stands behind a note at `unsettled` is not read right yet.
    pub(super) fn refuse(&mut self, read: &AltRead, text: &str, unsettled: Option<usize>) -> bool {
        let misread = self.misread(read);
        let Some(right) = right_end(&misread, text) else {
            return false;
        };
        if let Some(from) = unsettled.filter(|&from| self.stage == Stage::Exact && from < right) {
            let exact = read.formed.iter().filter(|alt| alt.end < from);
            self.formed_exactly.extend(exact.map(|alt| alt.start));
            self.settled = starts(read).collect();
            self.text.retain(|&at, _| at < from);
            self.next(Stage::Settled);
            return true;
        }
        self.reads += 1;
        let formed: HashSet<usize> = starts(read).collect();
        match self.stage {
            Stage::Exact => {
                let places = misread.iter().map(|kept| kept.place);
                self.comments.extend(places.filter(|&at| at <= right));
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
        // The later stages go by the images alone, but for the `%%` in those that are confirmed.
        self.comments.clear();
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

    /// Each `%%` that a pass of the read kept where no image formed, in source order. A refused
    /// opener may still form one, at another `]` once a `%%` is a comment; that one keeps none.
    fn misread(&mut self, read: &AltRead) -> Vec<Kept> {
        let mut misread = std::mem::take(&mut self.kept);
        if misread.is_empty() {
            return misread;
        }
        misread.reverse();
        let alts = read.formed.iter();
        let mut images = ImageSweep::new(alts.filter(|alt| self.keeps(alt.start)));
        misread.retain(|kept| !images.covers(kept.place));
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
        right = Some(kept.place);
        if kept.place != kept.at {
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

/// Tells which offsets stand in an ascending list, for offsets asked in ascending order.
struct Ascending<I: Iterator>(std::iter::Peekable<I>);

impl<I: Iterator<Item = usize>> Ascending<I> {
    fn new(offsets: I) -> Self {
        Self(offsets.peekable())
    }

    fn holds(&mut self, at: usize) -> bool {
        while self.0.next_if(|&offset| offset < at).is_some() {}
        self.0.peek() == Some(&at)
    }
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
