//! C2-I-074 for a content that is read in parts which may end in notes: which `%%` are comments.
//!
//! Each `%%` that stands in no image is settled in its turn. Nothing is settled by a guess: where a
//! part takes too many reads, the reading stops.
use super::budget::ReadBound;
use super::lines::{FirstLines, LineStart, NEVER, OpenLines};
use super::entries::EntryTable;
use super::seen::SeenSigns;
use super::signs::PassSigns;
use crate::hash::AddrSet;
use crate::inline::alt_images::{AltImages, AltRead, charge};
use crate::inline::note_record::OpenAt;
use crate::inline::scan::comment_text_end;
use std::ops::Range;

pub(in crate::inline) struct PartImages<'t> {
    text: &'t str,
    depth_cap: usize,
    /// Each `%%` of the text, and each line feed.
    percents: Vec<usize>,
    breaks: Vec<usize>,
    settled: AltImages,
    /// The `%%` that some pass kept in a label.
    in_labels: AddrSet<usize>,
    /// The line starts of the last pass that came to the end, and those of the one that came furthest
    /// since, or of a later one that these two did not tell enough.
    record: OpenLines,
    near: OpenLines,
    entries: EntryTable,
    /// The last `%%` settled since the brackets of the notes were last read, and before that.
    settled_now: Option<usize>,
    settled_first: Option<usize>,

    /// The reads of the part, and the last comment settled in it.
    bound: ReadBound,
    settled_to: Option<usize>,

    /// What the earlier passes of the read kept, and all had when `start_passes` was called.
    earlier: SeenSigns,
    kept_first: Vec<usize>,
    unsure_to: Option<usize>,
    /// Whether the last pass kept each `%%` that the last read settled.
    settled_shown: bool,
    /// The last pass.
    last: AltRead,
    last_signs: PassSigns,
    /// Whether the reading would take a guess.
    pub(super) has_stopped: bool,
}

impl<'t> PartImages<'t> {
    pub(super) fn new(text: &'t str, depth_cap: usize) -> Self {
        let bytes = text.as_bytes();
        let pairs = bytes.windows(2).enumerate().filter(|(_, pair)| *pair == b"%%");
        Self {
            text,
            depth_cap,
            percents: pairs.map(|(at, _)| at).collect(),
            breaks: memchr::memchr_iter(b'\n', bytes).collect(),
            settled: AltImages::default(),
            in_labels: AddrSet::default(),
            record: OpenLines::default(),
            near: OpenLines::default(),
            entries: EntryTable::default(),
            settled_now: None,
            settled_first: None,
            bound: ReadBound::default(),
            settled_to: None,
            earlier: SeenSigns::default(),
            kept_first: Vec::new(),
            unsure_to: None,
            settled_shown: true,
            last: AltRead::default(),
            last_signs: PassSigns::default(),
            has_stopped: false,
        }
    }

    pub(in crate::inline) const fn settled(&self) -> &AltImages {
        &self.settled
    }

    pub(super) fn into_comments(self) -> AddrSet<usize> {
        self.settled.comments()
    }

    // The reads and passes.

    /// Starts a read, or reads the same part `again`: what the passes of the first read kept counts
    /// too. Returns behind where the record of the notes still holds.
    pub(super) fn start_read(&mut self, again: bool) -> Option<usize> {
        let before = if again { self.settled_first } else { None };
        self.settled_first = self.settled_now.take().max(before);
        let holds_behind = self.settled_first.max(self.unsure_to);
        self.forget_read(again);
        holds_behind
    }

    /// The same for a read inside a note, which the record does not tell of.
    pub(super) fn start_read_in_note(&mut self) {
        self.forget_read(false);
    }

    fn forget_read(&mut self, again: bool) {
        self.settled.start_read();
        self.unsure_to = None;
        if again {
            self.keep_last();
        } else {
            self.earlier.clear();
        }
        self.last.clear_kept();
    }

    fn keep_last(&mut self) {
        self.earlier.add(&self.last.kept_signs());
    }

    /// A caret pair at `at` stands in an open note, and its brackets may pair in another way where the
    /// caret is text.
    pub(super) fn caret_in_note(&mut self, at: usize) {
        self.settled.add_caret_in_note(Some(at));
    }

    /// The passes start that settle the notes, from those that the first pass has read so far.
    pub(super) fn start_passes(&mut self) {
        self.kept_first = self.earlier.with(&self.last.kept_signs(), usize::MAX);
    }

    /// The first pass has to read on, and may find that other notes close. What the later ones kept
    /// since `start_passes` is no part of the read then: an atom may hold it in each pass that goes by
    /// the right notes.
    pub(super) fn drop_passes(&mut self) {
        self.forget_signs();
        self.earlier.add(&self.kept_first);
    }

    /// The content is read again as if nothing were known of it but its comments.
    pub(super) fn forget_signs(&mut self) {
        self.earlier.clear();
        self.last.clear_kept();
    }

    pub(super) fn start_pass(&mut self) -> PassSigns {
        self.keep_last();
        self.last.clear_kept();
        PassSigns::new(std::mem::take(&mut self.entries), self.earlier.len())
    }

    pub(super) fn end_pass(&mut self, read: AltRead, mut signs: PassSigns) {
        self.settled.add_caret_in_note(read.caret_in_note);
        self.unsure_to = self.unsure_to.max(signs.unsure_to);
        self.in_labels.extend(read.kept_in_labels());
        self.entries = std::mem::take(&mut signs.entries);
        self.last = read;
        self.last_signs = signs;
    }

    /// The last pass ended at `end`, and its notes are settled by those of `first`. The last one that is
    /// text and closed over some text starts at `last_span`.
    pub(super) fn finish_notes(&mut self, end: usize, first: &FirstLines, last_span: Option<usize>) {
        let is_whole = end == self.text.len();
        if !is_whole && !self.last_signs.is_untold && end <= self.near.end {
            return;
        }
        let lines = if is_whole { &mut self.record } else { &mut self.near };
        std::mem::swap(lines, &mut self.last_signs.starts);
        lines.finish(end, is_whole, self.last.peak, self.last.images());
        lines.first.clone_from(first);
        lines.last_span = last_span;
        self.last_signs.starts.forget();
    }

    /// Whether the notes behind a first pass that stands at `open` are those of the record which told
    /// that the images open there form nothing.
    pub(super) fn has_told_notes(&self, open: &OpenAt) -> bool {
        let lines = self.lines_of(self.last_signs.told_near);
        lines.first.has_notes_of(open, lines.last_span, self.depth_cap)
    }

    const fn lines_of(&self, is_near: bool) -> &OpenLines {
        if is_near { &self.near } else { &self.record }
    }

    /// The last pass ended in front of text that closes brackets, as an earlier read told: those count
    /// for the lines in front too.
    fn close_told(&mut self) {
        if self.last_signs.open_from.is_some() {
            self.last.close_behind(self.last_signs.told_lowest);
        }
    }

    /// What `lines` tell of the images that are open at `line`, as long as the notes behind are theirs.
    fn told_by(&self, lines: &OpenLines, line: &LineStart, entries: &EntryTable) -> Option<usize> {
        lines.first.line(line.at)?;
        lines.forms_from(line, entries, self.depth_cap)
    }

    // What a pass asks.

    /// Whether the `%%` at `at` is text for now. Where no image is open none can close over it, unless
    /// the notes turn a caret pair in front of it into a bracket: an opener that stood in its label is
    /// open then.
    pub(in crate::inline) fn keeps(&self, at: usize, in_image: bool, read: &AltRead, signs: &mut PassSigns) -> bool {
        if self.settled.is_comment(at) {
            signs.passed_comment = true;
            return false;
        }
        signs.met = Some(at);
        read.closing || (!read.cut.contains(&at) && (in_image || self.settled.follows_caret(at, read, self.text)))
    }

    /// Whether an open image may still cover a `%%` in front of `to` that no image covers so far.
    pub(in crate::inline) fn is_undecided(&self, to: usize, read: &AltRead, signs: &mut PassSigns) -> bool {
        // A `%%` that an earlier pass kept may stand in an atom now.
        while let Some(at) = signs.before.checked_sub(1).and_then(|last| self.earlier.at(last)).filter(|&at| at < to) {
            signs.before -= 1;
            if !read.shows(at) && !read.covers(at) {
                signs.hidden_loose.push(at);
            }
        }
        (read.loose.is_some() && signs.covering > 0) || (!signs.hidden_loose.is_empty() && signs.openers() > 0)
    }

    pub(super) fn is_last_undecided(&mut self, to: usize) -> bool {
        let mut signs = std::mem::take(&mut self.last_signs);
        let is_undecided = self.is_undecided(to, &self.last, &mut signs);
        self.last_signs = signs;
        is_undecided
    }

    /// Whether an earlier pass tells that no image which is open at the line start `at` forms over the
    /// first `%%` that none covers so far.
    pub(in crate::inline) fn stays_loose(&self, at: usize, read: &AltRead, signs: &mut PassSigns) -> bool {
        let Some(line) = signs.line.filter(|line| line.at == at && Some(at) > read.last_cut) else {
            return false;
        };
        let told = self.told_by(&self.record, &line, &signs.entries);
        signs.told_near = told.is_none();
        let told = told.or_else(|| self.told_by(&self.near, &line, &signs.entries));
        signs.is_untold |= told.is_none();
        let first = signs.hidden_loose.first().copied().into_iter().chain(read.loose).min();
        let Some(from) = told.filter(|&from| from >= first.unwrap_or(NEVER)) else {
            return false;
        };
        signs.open_from = Some(from);
        signs.told_lowest = self.lines_of(signs.told_near).lowest_behind(&line);
        true
    }

    /// Whether a read or a settled comment stands in the part in front of `to`.
    pub(in crate::inline) fn has_signs(&self, to: usize, read: &AltRead, signs: &PassSigns) -> bool {
        read.keeps_any()
            || signs.passed_comment
            || self.earlier.first().is_some_and(|at| at < to)
            || self.settled_to.is_some_and(|at| at < to)
    }

    /// Whether no image around the note at `note` formed so far, and an earlier pass tells that none
    /// forms behind the last line start.
    pub(in crate::inline) fn outer_stay_open(&self, note: usize, read: &AltRead, signs: &PassSigns) -> bool {
        let Some(line) = signs.line else {
            return false;
        };
        let tells = |lines: &OpenLines| {
            lines.last_span < Some(line.at) && self.told_by(lines, &line, &signs.entries) == Some(NEVER)
        };
        read.images().first().is_none_or(|image| image.start > note) && (tells(&self.record) || tells(&self.near))
    }

    // What a read settles.

    fn add_comment(&mut self, at: usize) {
        if self.settled.settle(at) {
            self.settled_now = self.settled_now.max(Some(at));
            self.record.settle(at);
            self.near.settle(at);
        }
    }

    fn settle(&mut self, at: usize) {
        self.settled_shown &= self.last.shows(at);
        self.add_comment(at);
        self.settled_to = self.settled_to.max(Some(at));
    }

    pub(super) fn start_part(&mut self) {
        self.bound = ReadBound::default();
        self.settled_to = None;
    }

    /// The part ends at `end`. A `%%` behind it that cut a label in front of it is a comment there too.
    pub(super) fn end_part(&mut self, end: usize) {
        for at in std::mem::take(&mut self.last.cut) {
            if at >= end {
                self.add_comment(at);
            }
        }
        self.start_part();
    }

    /// The `%%` that some pass of the read kept and that stand in no image, in source order. The last
    /// pass read one in another atom where it still cuts a label in an earlier one. Those that a read
    /// behind the end `to` of the part decides are left out.
    fn misread(&self, to: usize) -> Vec<usize> {
        let signs = &self.last_signs;
        let left_from = match signs.open_from {
            _ if to >= self.text.len() => usize::MAX,
            Some(from) => from.min(to),
            None if signs.covering == 0 => signs.behind.map_or(to, |from| from.min(to)),
            None => to,
        };
        self.outside(self.last.images(), left_from)
    }

    /// The `%%` in front of `to` that some pass of the read kept outside `images`.
    fn outside(&self, images: &[Range<usize>], to: usize) -> Vec<usize> {
        let mut signs = self.earlier.with(&self.last.kept_signs(), to);
        let mut covered = Covered::new(images);
        signs.retain(|&at| !covered.holds(at));
        signs
    }

    /// The first `%%` in front of `to` that some pass of the read kept outside `images`.
    pub(super) fn first_outside(&self, images: &[Range<usize>], to: usize) -> Option<usize> {
        self.outside(images, to).first().copied()
    }

    /// Whether the read that ended at `end` left no `%%` to settle.
    pub(super) fn is_settled(&self, end: usize) -> bool {
        self.misread(end).is_empty()
    }

    /// The `%%` in `part` that no pass of the read kept and no image of the last one holds, up to the
    /// first misread one. A pass that reads by other notes may show them.
    pub(super) fn unshown(&self, part: Range<usize>) -> Vec<usize> {
        let end = self.misread(part.end).first().copied().unwrap_or(part.end);
        self.unshown_in(part.start..end).collect()
    }

    fn unshown_in(&self, part: Range<usize>) -> impl Iterator<Item = usize> + '_ {
        let mut known = self.earlier.with(&self.last.kept_signs(), part.end).into_iter().peekable();
        let mut covered = Covered::new(self.last.images());
        let first = self.percents.partition_point(|&at| at < part.start);
        let mut next = part.start;
        let percents = self.percents.get(first..).unwrap_or_default().iter().copied();
        percents.take_while(move |&at| at < part.end).filter(move |&at| {
            // Two signs that overlap are not both the start of a pair.
            if at < next {
                return false;
            }
            next = at + 2;
            while known.next_if(|&sign| sign < at).is_some() {}
            let is_known = known.peek() == Some(&at);
            !covered.holds(at) && !is_known && !self.settled.is_comment(at) && self.settled.in_bounds(at, self.text)
        })
    }

    /// Settles the `%%` at `at`, which only a pass on the side shows, unless the `part` has used up its
    /// reads.
    pub(super) fn settle_hidden(&mut self, at: usize, part: Range<usize>) -> bool {
        let charge = self.charge(part);
        if self.bound.is_last(charge) {
            self.has_stopped = true;
            return false;
        }
        self.bound.add(charge);
        self.settle(at);
        true
    }

    /// Settles the `%%` at `at`, which a walk inside a note found outside every image.
    pub(super) fn settle_in_note(&mut self, at: usize) {
        self.settle(at);
    }

    /// The last `%%` that the last read settled, where the last pass kept each of them.
    pub(super) fn last_settled(&self) -> Option<usize> {
        self.settled_now.filter(|_| self.settled_shown)
    }

    /// The last comment settled in the part.
    pub(super) const fn settled_to(&self) -> Option<usize> {
        self.settled_to
    }

    pub(super) const fn last_met(&self) -> Option<usize> {
        self.last_signs.met
    }

    /// Settles the leftmost `%%` that the read of `part` kept outside an image as a comment, and those
    /// behind it that do not depend on it. Returns whether the part needs another read.
    pub(super) fn settle_part(&mut self, part: Range<usize>) -> bool {
        self.settled_shown = true;
        let mut misread = self.misread(part.end);
        if misread.is_empty() {
            return false;
        }
        let charge = self.charge(part);
        if self.bound.is_last(charge) {
            self.has_stopped = true;
            return false;
        }
        self.close_told();
        let is_free = self.end_at_unshown(&mut misread, charge);
        self.settle_run(&misread);
        if !is_free {
            self.bound.add(charge);
        }
        true
    }

    fn charge(&self, part: Range<usize>) -> usize {
        charge(self.text.get(part).unwrap_or_default())
    }

    /// Cuts `misread` in front of the first `%%` between its ends that no pass shows. Once one in front
    /// is a comment, another note may be the first that stays open, and its pass may show that one.
    /// Returns whether the run costs nothing.
    fn end_at_unshown(&mut self, misread: &mut Vec<usize>, charge: usize) -> bool {
        if !self.bound.may_end_early(charge) {
            return false;
        }
        let ends = misread.first().zip(misread.last()).map_or(0..0, |(&first, &last)| first..last);
        let Some(hidden) = self.unshown_in(ends).next() else {
            return false;
        };
        misread.truncate(misread.partition_point(|&at| at < hidden));
        self.bound.end_early()
    }

    /// Makes the leading `%%` of `misread` comments, up to the first one that what follows depends on.
    fn settle_run(&mut self, misread: &[usize]) {
        let mut room = self.depth_cap.checked_sub(self.last.peak + 1);
        let mut number = 0;
        let mut line_end = 0;
        for &at in misread {
            self.settle(at);
            if at < line_end {
                continue;
            }
            if self.in_labels.contains(&at) {
                return;
            }
            if let Some(end) = comment_text_end(self.text, at) {
                line_end = end;
                continue;
            }
            let Some(&end) = self.breaks.get(self.breaks.partition_point(|&end| end < at)) else {
                return;
            };
            line_end = end;
            if self.settled.has_caret_in_note() || !self.last.follows_alone(at, end, &mut number, &mut room) {
                return;
            }
        }
    }
}

/// Tells of places in ascending order whether an image holds them.
struct Covered<'i> {
    images: std::iter::Peekable<std::slice::Iter<'i, Range<usize>>>,
}

impl<'i> Covered<'i> {
    fn new(images: &'i [Range<usize>]) -> Self {
        Self { images: images.iter().peekable() }
    }

    fn holds(&mut self, at: usize) -> bool {
        while self.images.next_if(|image| image.end < at).is_some() {}
        self.images.peek().is_some_and(|image| image.start < at)
    }
}
