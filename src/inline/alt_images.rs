//! Which `%%` behind an image opener are alt text (C2-I-024, C2-I-074).
//!
//! A `%%` is text while it stands in an image, else a comment. The leftmost one that stands in none
//! is settled first, since it takes the brackets behind it, and the content is read again. A read
//! keeps every `%%` that may stand in an image.
use super::closed_lines::ClosedLines;
use crate::hash::AddrSet;
use std::cell::OnceCell;
use std::collections::HashSet;
use std::ops::Range;

/// A content may read this many bytes again, or `EXACT_READS` times its length, so the cost stays
/// linear in a document of many contents.
const FREE_BYTES: usize = 1 << 14;
const EXACT_READS: usize = 8;
/// The reads behind the exact ones: these settle as much as an exact one, without the openers that
/// form no image.
const NARROW_READS: usize = 8;
/// Then each read settles all it shows. After these no `%%` that is left stays text but those in
/// front of the first one not settled.
const HASTY_READS: usize = 8;
/// Those of them that are left in a long content where the notes do not settle, so that no read is
/// exact and each takes all passes.
const UNSETTLED_READS: usize = 2;

/// What one pass read of the images.
#[derive(Default)]
pub(super) struct AltRead {
    /// The `![` that opened a bracket.
    pub(super) openers: Vec<Opener>,
    /// The start of the alt text of each `![` that a bracket closed, and the place of that bracket.
    pub(super) closed: Vec<(usize, usize)>,
    /// Each `%%` kept as text, in source order; empty once `AltImages` took it over.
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
    pub(super) lines: ClosedLines,
    /// The most entries that were open where an opener was read.
    pub(super) peak: usize,
    /// The first bracket that met the depth cap (C2-I-118).
    pub(super) capped: Option<usize>,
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
    /// The `%%` that the reads so far settled as comments.
    comments: AddrSet<usize>,
    /// The `%%` that are text while all others are comments: past the last read, and in the read
    /// that shows the openers for `refuse`.
    texts: Option<AddrSet<usize>>,
    /// Whether the last read was to show the openers, which text behind a `%%` hides.
    reveals: bool,
    /// The openers that form no image, known behind the exact reads.
    refused: HashSet<usize>,
    reads: usize,
    /// What the passes of this read kept, as each settles the notes for the next.
    kept: Vec<Kept>,
    /// The first caret pair in an open note that a pass of this read met.
    caret_in_note: Option<usize>,
    /// The first `![` and the last `]` of the content.
    bounds: OnceCell<Option<(usize, usize)>>,
}

impl AltImages {
    fn is_comment(&self, at: usize) -> bool {
        self.comments.contains(&at)
    }

    /// Whether a pass meets the `%%` at `at` as a comment for the first time.
    pub(super) fn is_new_comment(&self, at: usize, read: &AltRead) -> bool {
        !self.is_comment(at) && !read.cut.contains(&at)
    }

    /// Whether an image may form from the opener with the alt text at `start`.
    pub(super) fn may_form(&self, start: usize) -> bool {
        !self.refused.contains(&start)
    }

    pub(super) fn reveals(&self) -> bool {
        self.reveals
    }

    /// The images of a first read with the comments settled so far.
    pub(super) fn settled(&self) -> Self {
        Self {
            comments: self.comments.clone(),
            ..Self::default()
        }
    }

    /// Goes on without the openers that form no image.
    pub(super) fn refuse(&mut self, unformed: HashSet<usize>) {
        self.refused = unformed;
        self.reveals = false;
        self.texts = None;
    }

    /// Whether the `%%` at `at` is text for now, inside an open image or not. Where none is open,
    /// the notes may still show one.
    pub(super) fn keeps(&self, at: usize, in_image: bool, read: &AltRead, text: &str) -> bool {
        if let Some(texts) = &self.texts {
            return texts.contains(&at);
        }
        if self.is_comment(at) || !read.closing && read.cut.contains(&at) {
            return false;
        }
        let caret = self.caret_in_note.or(read.caret_in_note);
        in_image
            || read.closing
            || caret.is_some_and(|caret| caret < at) && self.in_bounds(at, text)
    }

    fn in_bounds(&self, at: usize, text: &str) -> bool {
        let bounds = self
            .bounds
            .get_or_init(|| text.find("![").zip(text.rfind(']')));
        bounds.is_some_and(|(first, last)| first < at && at < last)
    }

    pub(super) fn start_read(&mut self) {
        self.caret_in_note = None;
        self.kept.clear();
    }

    pub(super) fn end_pass(&mut self, read: &mut AltRead) {
        self.caret_in_note = self.caret_in_note.or(read.caret_in_note);
        self.kept.append(&mut read.kept);
    }

    /// Skips most reads of a content whose notes do not settle, unless `FREE_BYTES` covers them.
    pub(super) fn shorten(&mut self, text: &str) {
        let exact = exact_reads(text);
        if exact == EXACT_READS {
            let last = exact + NARROW_READS + HASTY_READS;
            self.reads = self.reads.max(last - UNSETTLED_READS);
        }
    }

    /// Settles the leftmost `%%` that stands in no image of `read`, the last pass, and those behind
    /// it that do not depend on it. Returns whether `text` is to be read again.
    pub(super) fn settle(&mut self, read: &AltRead, text: &str, depth_cap: usize) -> bool {
        if self.kept.is_empty() {
            return false;
        }
        let misread = self.misread(read);
        let Some(first) = misread.first() else {
            return false;
        };
        if let Some(texts) = &mut self.texts {
            let settled = texts.is_empty();
            texts.clear();
            return !settled;
        }
        self.reads += 1;
        let exact = exact_reads(text);
        let narrow = exact + NARROW_READS;
        if self.reads <= narrow {
            self.settle_run(&misread, read, text, depth_cap);
        } else {
            self.settle_all(&misread, read);
        }
        self.reveals = self.reads == exact;
        if self.reveals || self.reads > narrow + HASTY_READS {
            let kept = self.kept.iter().map(|kept| kept.at);
            self.texts = Some(kept.filter(|&at| at < first.at).collect());
        }
        true
    }

    /// Makes the leading `%%` of `misread` comments, up to the first one that what follows depends
    /// on.
    fn settle_run(&mut self, misread: &[Kept], read: &AltRead, text: &str, depth_cap: usize) {
        let mut room = depth_cap.checked_sub(read.peak + 1);
        let mut line_end = 0;
        for kept in misread {
            self.comments.insert(kept.at);
            if kept.at < line_end {
                continue;
            }
            if kept.in_label {
                return;
            }
            if let Some(end) = super::scan::comment_text_end(text, kept.at) {
                line_end = end;
                continue;
            }
            let rest = text.get(kept.at..).unwrap_or_default();
            let Some(length) = rest.find('\n') else {
                return;
            };
            line_end = kept.at + length;
            if !self.follows_alone(kept.at, line_end, read, &mut room) {
                return;
            }
        }
    }

    /// Whether the text behind the line of the `%%` at `at` reads the same once that is a comment.
    /// `room` is how many more entries may be open before an opener is text, `None` when one was.
    fn follows_alone(
        &self,
        at: usize,
        line_end: usize,
        read: &AltRead,
        room: &mut Option<usize>,
    ) -> bool {
        if self.caret_in_note.is_some() {
            return false;
        }
        // Without a caret pair in a note the read took one pass, so the numbers are those of `read`.
        let number = self.kept.partition_point(|kept| kept.at < at);
        let Some(line) = read.lines.line_of(number, line_end) else {
            return false;
        };
        match room {
            // One entry less lets another opener in.
            None => !line.opens && line.reopened == 0,
            Some(room) => {
                *room = room.saturating_sub(line.reopened);
                line.reopened == 0 || *room > 0
            }
        }
    }

    /// Makes each `%%` of `misread` a comment, but those behind a capped opener, which a comment may
    /// let in.
    fn settle_all(&mut self, misread: &[Kept], read: &AltRead) {
        let capped = read.capped.unwrap_or(usize::MAX);
        let before = misread.partition_point(|kept| kept.at < capped);
        let count = if before > 0 { before } else { misread.len() };
        let settled = misread.iter().take(count);
        self.comments.extend(settled.map(|kept| kept.at));
    }

    /// Each `%%` that some pass of the read kept and that stands in no image of `read`, the last
    /// one, in source order.
    fn misread(&mut self, read: &AltRead) -> Vec<Kept> {
        self.kept.sort_by_key(|kept| (kept.at, !kept.in_label));
        let mut images = read.formed.iter().rev().peekable();
        let mut outermost = usize::MAX;
        let mut misread = Vec::new();
        for kept in self.kept.iter().rev() {
            while let Some(alt) = images.next_if(|alt| alt.end > kept.at) {
                outermost = outermost.min(alt.start);
            }
            if kept.at < outermost {
                misread.push(*kept);
            }
        }
        misread.reverse();
        misread.dedup_by_key(|kept| kept.at);
        misread
    }
}

/// How often a content may be read exactly. The space behind a `%%` is not counted: the writer adds
/// one (C2-A-074), and what it wrote gets as many reads as the source had.
fn exact_reads(text: &str) -> usize {
    let length = text.len() - text.matches("%% ").count();
    EXACT_READS.max(FREE_BYTES / length.max(1))
}
