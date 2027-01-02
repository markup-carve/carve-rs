//! Which `%%` behind an image opener are alt text (C2-I-024, C2-I-074).
//!
//! A `%%` is text while it stands in an image, else a comment. The leftmost one that stands in none
//! is settled first, since it takes the brackets behind it, and the content is read again. A read
//! keeps every `%%` that may stand in an image.
use super::closed_lines::{ClosedLine, ClosedLines};
use super::second::PassSigns;
use crate::hash::AddrSet;
use std::cell::OnceCell;
use std::ops::Range;

/// A part of a content may be read this often, or as often as `FREE_BYTES` allow, one leftmost `%%`
/// at a time, so the cost stays linear in a document of many contents.
const EXACT_READS: usize = 16;
/// After this many reads, or as many as `FREE_BYTES` allow, a content goes on in parts.
const WHOLE_READS: usize = 8;
const FREE_BYTES: usize = 1 << 14;
/// Then each read settles all it shows. After these no `%%` that is left stays text but those in
/// front of the first one not settled.
const HASTY_READS: usize = 8;
/// Those of them that are left in a long part where the notes do not settle, so that no read is
/// exact and each takes all passes.
const UNSETTLED_READS: usize = 2;

/// The reads of one part so far.
#[derive(Default)]
struct Budget {
    reads: usize,
    spent: usize,
    /// Those of the reads that settled all they showed.
    hasty: usize,
}

impl Budget {
    /// Whether the read that counts `charge` is past this many reads and the free bytes.
    const fn exceeds(&self, reads: usize, charge: usize) -> bool {
        self.reads >= reads && self.spent + charge > FREE_BYTES
    }

    /// Counts a read; returns whether it is exact.
    fn take(&mut self, charge: usize, notes_settled: bool) -> bool {
        if !notes_settled && WHOLE_READS * charge > FREE_BYTES {
            self.hasty = self.hasty.max(HASTY_READS - UNSETTLED_READS);
        }
        let exact = self.hasty == 0 && !self.exceeds(EXACT_READS, charge);
        self.reads += 1;
        self.spent += charge;
        self.hasty += usize::from(!exact);
        exact
    }
}

/// What a read of `text` counts. The space behind a `%%` is not counted: the writer adds one
/// (C2-A-074), and what it wrote gets as many reads as the source had.
pub(super) fn charge(text: &str) -> usize {
    text.len() - text.matches("%% ").count()
}

/// What one pass read of the images.
#[derive(Default)]
pub(super) struct AltRead {
    /// Each `%%` kept as text, in source order; empty once `AltImages` took it over.
    kept: Vec<Kept>,
    /// The last `%%` kept so far, also in a part in front.
    pub(super) last_kept: Option<usize>,
    /// The first `%%` kept that no image covers so far.
    pub(super) loose: Option<usize>,
    /// Whether the pass met a `%%` at all.
    pub(super) met_percent: bool,
    /// Each `%%` that cut a label, which is a comment behind it too.
    pub(super) cut: AddrSet<usize>,
    pub(super) last_cut: Option<usize>,
    /// Each `%%` that the pass took as a comment though it is not settled.
    pub(super) passed: Vec<usize>,
    /// The first caret pair in an open note. The notes may turn it into a bracket (C2-I-089), and
    /// an opener in its label then opens an image.
    pub(super) caret_in_note: Option<usize>,
    /// Whether an opener with a kept `%%` behind it closes now: its image rests on its label.
    pub(super) closing: bool,
    /// The alt texts of the images that formed and that no other one holds, in source order.
    formed: Vec<Range<usize>>,
    pub(super) lines: ClosedLines,
    /// The most entries that were open where an opener was read.
    pub(super) peak: usize,
    /// The first bracket that met the depth cap (C2-I-118).
    pub(super) capped: Option<usize>,
    /// For a pass in parts that may end in notes.
    pub(super) signs: Option<Box<PassSigns>>,
}

impl AltRead {
    /// What a scan that reads a note at `start` ahead of `read` knows: it takes each `%%` as that
    /// one does.
    pub(super) fn ahead(read: &Self, start: usize) -> Self {
        Self {
            last_kept: read.last_kept,
            // Each label that runs past `start` is cut at the first `%%` behind it.
            cut: read.last_cut.filter(|&at| at > start).into_iter().collect(),
            caret_in_note: read.caret_in_note,
            ..Self::default()
        }
    }

    pub(super) fn cut_label(&mut self, at: usize) {
        self.cut.insert(at);
        self.last_cut = self.last_cut.max(Some(at));
    }

    pub(super) fn keep(&mut self, at: usize, in_label: bool) {
        self.kept.push(Kept { at, in_label });
        self.last_kept = Some(at);
        if self.loose.is_none()
            && let Some(signs) = &mut self.signs
        {
            signs.loosen();
        }
        self.loose.get_or_insert(at);
    }

    /// Whether a `%%` was kept behind `start`.
    pub(super) fn kept_behind(&self, start: usize) -> bool {
        self.last_kept.is_some_and(|at| at > start)
    }

    /// An image formed with this alt text.
    pub(super) fn form(&mut self, alt: Range<usize>) {
        while self.formed.pop_if(|image| image.start > alt.start).is_some() {}
        if let Some(signs) = &mut self.signs {
            signs.form(alt.start);
        }
        if self.loose.is_some_and(|loose| loose >= alt.start) {
            // One in the label behind the alt text is not covered.
            self.loose = self.last_kept.filter(|&at| at > alt.end);
            if self.loose.is_some()
                && let Some(signs) = &mut self.signs
            {
                signs.loosen();
            }
        }
        self.formed.push(alt);
    }

    pub(super) fn images(&self) -> &[Range<usize>] {
        &self.formed
    }

    /// Whether one of the images holds `at`.
    pub(super) fn covers(&self, at: usize) -> bool {
        let image = self.formed.get(self.formed.partition_point(|image| image.end < at));
        image.is_some_and(|image| image.start < at)
    }

    pub(super) const fn keeps_any(&self) -> bool {
        !self.kept.is_empty()
    }

    pub(super) fn kept_signs(&self) -> Vec<usize> {
        self.kept.iter().map(|kept| kept.at).collect()
    }

    pub(super) fn kept_in_labels(&self) -> impl Iterator<Item = usize> + '_ {
        self.kept.iter().filter(|kept| kept.in_label).map(|kept| kept.at)
    }

    pub(super) fn clear_kept(&mut self) {
        self.kept.clear();
    }

    /// Whether the pass kept the `%%` at `at`, and not only one in front of it.
    pub(super) fn shows(&self, at: usize) -> bool {
        let behind = self.kept.partition_point(|kept| kept.at <= at);
        behind.checked_sub(1).and_then(|last| self.kept.get(last)).is_some_and(|kept| kept.at == at)
    }

    /// The text behind the pass leaves `left` brackets open, or closes one more than there are.
    pub(super) fn close_behind(&mut self, left: Option<usize>) {
        self.lines.close(left);
    }

    /// Whether the text behind the line of the `%%` at `at` reads the same once that is a comment; for
    /// ones asked in source order. `number` is how many of the kept ones stand in front of it, and
    /// `room` how many more entries may be open before an opener is text, `None` when one was.
    pub(super) fn follows_alone(
        &self,
        at: usize,
        line_end: usize,
        number: &mut usize,
        room: &mut Option<usize>,
    ) -> bool {
        let mut behind = self.kept.iter().skip(*number);
        let Some(next) = behind.position(|kept| kept.at == at) else {
            return false;
        };
        *number += next;
        self.lines.line_of(*number, line_end).is_some_and(|line| leaves_room(&line, room))
    }
}

/// Whether what follows `line` reads the same with fewer entries open there.
fn leaves_room(line: &ClosedLine, room: &mut Option<usize>) -> bool {
    match room {
        // One entry less lets another opener in.
        None => !line.opens && line.reopened == 0,
        Some(room) => {
            *room = room.saturating_sub(line.reopened);
            line.reopened == 0 || *room > 0
        }
    }
}

#[derive(Clone, Copy)]
struct Kept {
    at: usize,
    in_label: bool,
}

#[derive(Default)]
pub(super) struct AltImages {
    /// The `%%` that the reads so far settled as comments.
    comments: AddrSet<usize>,
    /// Behind the last one of them that was settled since the record of the rest was made.
    settled_to: usize,
    /// Past the last read: the `%%` that are text while all others are comments.
    texts: Option<AddrSet<usize>>,
    budget: Budget,
    /// Whether a read settled what no exact one showed.
    pub(super) is_guess: bool,
    /// Whether only exact reads settle, as many as an allowance of the content has bytes for, and
    /// whether that is used up.
    exact_only: bool,
    is_used_up: bool,
    /// The first `%%` that stood in no image when it was.
    exact_to: usize,
    /// What the passes of this read kept, as each settles the notes for the next.
    kept: Vec<Kept>,
    /// The first caret pair in an open note that a pass of this read met.
    caret_in_note: Option<usize>,
    /// The first `![` and the last `]` of the content.
    bounds: OnceCell<Option<(usize, usize)>>,
}

impl AltImages {
    /// The images of a content of which each comment is known.
    pub(super) fn of_comments(comments: AddrSet<usize>) -> Self {
        Self { comments, ..Self::default() }
    }

    #[cfg(test)]
    pub(super) fn has_comments(&self) -> bool {
        !self.comments.is_empty()
    }

    /// The first `%%` that some pass of the read kept and that stands in none of the `images`.
    #[cfg(test)]
    pub(super) fn first_kept_outside(&self, images: &[Range<usize>]) -> Option<usize> {
        let outside = |at: &usize| !images.iter().any(|image| image.start < *at && *at < image.end);
        self.kept.iter().map(|kept| kept.at).filter(outside).min()
    }

    pub(super) fn is_comment(&self, at: usize) -> bool {
        self.comments.contains(&at)
    }

    /// Settles the `%%` at `at` as a comment; returns whether it was none.
    pub(super) fn settle(&mut self, at: usize) -> bool {
        self.comments.insert(at)
    }

    pub(super) fn add_caret_in_note(&mut self, at: Option<usize>) {
        self.caret_in_note = self.caret_in_note.into_iter().chain(at).min();
    }

    pub(super) const fn has_caret_in_note(&self) -> bool {
        self.caret_in_note.is_some()
    }

    /// Whether the notes may turn a caret pair in front of the `%%` at `at` into a bracket.
    pub(super) fn follows_caret(&self, at: usize, read: &AltRead, text: &str) -> bool {
        let caret = self.caret_in_note.into_iter().chain(read.caret_in_note).min();
        caret.is_some_and(|caret| caret < at) && self.in_bounds(at, text)
    }

    /// Whether a pass meets the `%%` at `at` as a comment for the first time.
    pub(super) fn is_new_comment(&self, at: usize, read: &AltRead) -> bool {
        !self.is_comment(at) && !read.cut.contains(&at)
    }

    /// Whether the `%%` at `at` is text for now, inside an open image or not. Where none is open,
    /// the notes may still show one.
    pub(super) fn keeps(&self, at: usize, in_image: bool, read: &AltRead, text: &str) -> bool {
        #[cfg(test)]
        if super::passes::modes::mode() == super::passes::modes::Mode::Literal {
            return !self.is_comment(at);
        }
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

    fn settle_each(&mut self, percents: impl Iterator<Item = usize>) {
        for at in percents {
            if self.comments.insert(at) {
                self.settled_to = self.settled_to.max(at + 1);
            }
        }
    }

    /// A record of the rest of the content is made with the comments settled so far.
    pub(super) const fn start_record(&mut self) {
        self.settled_to = 0;
    }

    /// Whether a scan that comes to `at` with an image open goes on to take each `%%` as the record
    /// of the rest did.
    pub(super) fn reads_as_recorded(&self, at: usize, read: &AltRead) -> bool {
        self.texts.is_none() && self.settled_to <= at && read.last_cut.is_none_or(|cut| cut < at)
    }

    /// Whether what a read finds may be recorded: each `%%` behind an open image is text.
    pub(super) const fn may_record(&self) -> bool {
        self.texts.is_none()
    }

    pub(super) fn in_bounds(&self, at: usize, text: &str) -> bool {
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

    /// Whether some pass of the read kept a `%%`, so that `settle` has to look at it.
    pub(super) fn is_unsettled(&self) -> bool {
        !self.kept.is_empty()
    }

    /// Whether `text` took the reads that it may take in one.
    pub(super) fn exceeds_whole(&self, text: &str) -> bool {
        self.budget.reads >= WHOLE_READS && self.budget.exceeds(WHOLE_READS, charge(text))
    }

    /// Whether a read of this part was no exact one.
    pub(super) const fn is_hasty(&self) -> bool {
        if self.exact_only { self.is_used_up } else { self.budget.hasty > 0 }
    }

    pub(super) const fn use_up(&mut self, is_used_up: bool) {
        self.is_used_up = is_used_up;
    }

    pub(super) fn comments(&self) -> AddrSet<usize> {
        self.comments.clone()
    }

    pub(super) const fn is_exact_only(&self) -> bool {
        self.exact_only
    }

    /// Goes back to where only `comments` were settled, and settles only what exact reads show.
    /// Returns what was settled.
    pub(super) const fn start_exact(&mut self, comments: AddrSet<usize>) -> AddrSet<usize> {
        self.exact_only = true;
        self.exact_to = 0;
        std::mem::replace(&mut self.comments, comments)
    }

    /// The exact reads settled the parts up to `exact_to`, and what stands in front of the first `%%`
    /// they left. From there on stands what `first` settled.
    pub(super) fn end_exact(&mut self, first: &AddrSet<usize>, exact_to: usize) {
        self.exact_only = false;
        let exact_to = exact_to.max(self.exact_to);
        self.settle_each(first.iter().copied().filter(|&at| at >= exact_to));
    }

    /// Goes on with a part that has a bound of its own.
    pub(super) fn start_part(&mut self) {
        self.budget = Budget::default();
        self.texts = None;
    }

    /// The part `part` is settled; `read` is its last pass. A `%%` behind it that cut a label in
    /// it is a comment there too. One that the part took as a comment is settled, since a read of the
    /// whole content may ask for it behind a note in front of the part.
    pub(super) fn end_part(&mut self, part: &Range<usize>, read: &AltRead, text: &str) {
        let behind = read.cut.iter().copied().filter(|&at| at >= part.end);
        self.settle_each(behind.chain(read.passed.iter().copied()));
        if let Some(texts) = self.texts.take() {
            let percents = text.get(part.clone()).unwrap_or_default().match_indices("%%");
            let percents = percents.map(|(at, _)| part.start + at);
            self.settle_each(percents.filter(|at| !texts.contains(at)));
        }
        self.start_part();
    }

    /// Settles the leftmost `%%` that stands in no image of `read`, the last pass over `part`, and
    /// those behind it that do not depend on it. Returns whether the part is to be read again.
    pub(super) fn settle_part(
        &mut self,
        read: &AltRead,
        notes_settled: bool,
        part: &Range<usize>,
        (text, depth_cap): (&str, usize),
    ) -> bool {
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
        if self.exact_only {
            if self.is_used_up {
                self.exact_to = first.at;
                return false;
            }
            self.settle_run(&misread, read, text, depth_cap);
            return true;
        }
        let charge = charge(text.get(part.clone()).unwrap_or_default());
        if self.budget.take(charge, notes_settled) {
            self.settle_run(&misread, read, text, depth_cap);
        } else {
            self.is_guess = true;
            self.settle_all(&misread, read);
        }
        if self.budget.hasty > HASTY_READS {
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
            self.settle_each(std::iter::once(kept.at));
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
        leaves_room(&line, room)
    }

    /// Makes each `%%` of `misread` a comment, but those that a comment in front of them may bring
    /// into an image: behind a capped opener, or in a label that such a comment takes the opener of.
    fn settle_all(&mut self, misread: &[Kept], read: &AltRead) {
        let capped = read.capped.unwrap_or(usize::MAX);
        let before = misread.partition_point(|kept| kept.at < capped);
        let count = if before > 0 { before } else { misread.len() };
        let settled = || misread.iter().take(count);
        let all_in_labels = settled().all(|kept| kept.in_label);
        let free = settled().enumerate().filter(|(n, kept)| *n == 0 || all_in_labels || !kept.in_label);
        self.settle_each(free.map(|(_, kept)| kept.at));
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
