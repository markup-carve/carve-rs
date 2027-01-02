//! C2-I-074: the line starts of a pass, each with how far down the rest closes the brackets that are
//! open there. A later pass that has the same entries there down to that depth reads the rest alike, so
//! it knows which of its open images form.
use super::entries::{EntryTable, Words};
use crate::inline::note_record::{BracketDetail, OpenAt};
use std::ops::Range;

/// What is open at the start of a line outside every note.
#[derive(Clone, Copy)]
pub(in crate::inline) struct LineStart {
    pub(in crate::inline) at: usize,
    /// The open brackets, and those below the first image.
    pub(in crate::inline) brackets: usize,
    pub(in crate::inline) below_images: Option<usize>,
    /// How many more entries could be open.
    pub(in crate::inline) room: usize,
    /// The number of the stack in the `EntryTable`, and the last marks between words.
    pub(in crate::inline) stack: Option<usize>,
    pub(in crate::inline) words: Words,
}

/// The line starts from number `first` on behind which the rest closes the brackets down to the depth
/// `lowest`, or to `None` where it closes one more than are open.
#[derive(Clone, Copy)]
struct Run {
    first: usize,
    lowest: Option<usize>,
}

/// The line starts of a pass in which every caret pair opens. Another such pass that starts a line at
/// one of them reads the rest alike, its notes included.
#[derive(Clone)]
pub(in crate::inline) struct FirstLines {
    /// Without those behind which a closer takes its tail by a bracket in front.
    starts: Vec<OpenAt>,
    /// The first such bracket.
    tail_from: usize,
    /// The most entries that were open where an opener was read.
    peak: usize,
}

impl Default for FirstLines {
    fn default() -> Self {
        Self { starts: Vec::new(), tail_from: usize::MAX, peak: 0 }
    }
}

impl FirstLines {
    pub(in crate::inline) fn new(detail: &BracketDetail, peak: usize) -> Self {
        let (starts, tail_from) = detail.line_starts();
        Self { starts, tail_from, peak }
    }

    /// The pass goes on `from` a place on as `rest` tells.
    pub(super) fn go_on(&mut self, from: usize, mut rest: Self) {
        self.starts.truncate(self.starts.partition_point(|line| line.at < from && line.at <= rest.tail_from));
        self.starts.append(&mut rest.starts);
        self.peak = self.peak.max(rest.peak);
    }

    /// Nothing asks for the lines in front of `at` any more.
    pub(super) fn drop_before(&mut self, at: usize) {
        self.starts.drain(..self.starts.partition_point(|line| line.at < at));
    }

    pub(super) fn line(&self, at: usize) -> Option<&OpenAt> {
        let number = self.starts.binary_search_by_key(&at, |line| line.at).ok()?;
        self.starts.get(number)
    }

    /// Whether the notes behind a pass that stands at the line start `open` are those of this one, the
    /// last of which that is text and closed over some text starts at `last_span`. Only such a note
    /// depends on the room there.
    pub(super) fn has_notes_of(&self, open: &OpenAt, last_span: Option<usize>, cap: usize) -> bool {
        self.line(open.at).is_some_and(|line| {
            let has_room = (line.depth, line.room) == (open.depth, open.room)
                || (self.peak < cap && self.peak + line.room < open.room + cap);
            has_room || last_span < Some(open.at)
        })
    }
}

#[derive(Default)]
pub(in crate::inline) struct OpenLines {
    starts: Vec<LineStart>,
    /// In ascending order of both.
    runs: Vec<Run>,
    /// The alt text of each image that formed and that no other one holds.
    images: Vec<Range<usize>>,
    /// The most entries that were open where the pass read an opener.
    peak: usize,
    /// The first pass of its read, and the last note that is text and closed over some text.
    pub(super) first: FirstLines,
    pub(super) last_span: Option<usize>,
    /// Where the pass ended, and whether that is the end of the content.
    pub(super) end: usize,
    is_whole: bool,
    /// The last `%%` settled since the pass. What stands in front of it may read in another way now.
    settled: Option<usize>,
}

/// Where the images that are open at a line start begin that form: none of them does.
pub(super) const NEVER: usize = usize::MAX;

impl OpenLines {
    pub(super) fn start(&mut self, line: LineStart) {
        self.runs.push(Run { first: self.starts.len(), lowest: Some(line.brackets) });
        self.starts.push(line);
    }

    /// A closing bracket leaves `depth` brackets open, or `None` where none was.
    pub(super) fn close(&mut self, depth: Option<usize>) {
        let mut first = None;
        while let Some(run) = self.runs.pop_if(|run| run.lowest > depth) {
            first = Some(run.first);
        }
        if let Some(first) = first {
            self.runs.push(Run { first, lowest: depth });
        }
    }

    pub(super) fn forget(&mut self) {
        self.starts.clear();
        self.runs.clear();
        self.end = 0;
    }

    pub(super) fn settle(&mut self, at: usize) {
        self.settled = self.settled.max(Some(at));
    }

    /// The pass ended at `end` with these `images`, and with the content or not.
    pub(super) fn finish(&mut self, end: usize, is_whole: bool, peak: usize, images: &[Range<usize>]) {
        self.end = end;
        self.is_whole = is_whole;
        self.settled = None;
        self.peak = peak;
        self.images.clear();
        self.images.extend_from_slice(images);
    }

    /// How many of the brackets open at `line` stay open behind it, or `None` where the rest closes one
    /// more. The pass may have had others below those that the rest closes.
    pub(super) fn lowest_behind(&self, line: &LineStart) -> Option<usize> {
        let number = self.starts.binary_search_by_key(&line.at, |start| start.at).ok()?;
        let known = self.starts.get(number)?;
        let run = self.runs.partition_point(|run| run.first <= number).checked_sub(1)?;
        let closed = known.brackets.saturating_sub(self.runs.get(run)?.lowest?);
        Some(line.brackets.saturating_sub(closed))
    }

    /// The start of the first image in front of `line` that forms behind it, or `NEVER`. `None` where
    /// the pass does not tell: the entries that the rest closes are others, there is other room
    /// (C2-I-118), or the pass ended before each of those images closed.
    pub(super) fn forms_from(&self, line: &LineStart, entries: &EntryTable, cap: usize) -> Option<usize> {
        if self.settled.is_some_and(|settled| line.at <= settled) {
            return None;
        }
        let number = self.starts.binary_search_by_key(&line.at, |start| start.at).ok()?;
        let known = self.starts.get(number)?;
        let run = self.runs.partition_point(|run| run.first <= number).checked_sub(1)?;
        let lowest = self.runs.get(run)?.lowest;
        let closed = lowest.map_or(known.brackets + 1, |lowest| known.brackets - lowest.min(known.brackets));
        let reaches_end = self.is_whole || line.below_images.is_none_or(|below| line.brackets <= closed + below);
        let stands_alike = lowest.is_some() || known.brackets == line.brackets;
        if !reaches_end
            || !stands_alike
            || !self.has_same_room(known.room, line.room, cap)
            || line.words != known.words
            || !entries.is_same(line.stack, known.stack, closed, lowest.is_none())
        {
            return None;
        }
        let image = self.images.get(self.images.partition_point(|image| image.end < line.at));
        Some(image.map(|image| image.start).filter(|&start| start < line.at).unwrap_or(NEVER))
    }

    /// As much room as the pass had, or enough for all that it opened where it found room for every
    /// opener.
    const fn has_same_room(&self, known: usize, room: usize, cap: usize) -> bool {
        room == known || (self.peak < cap && self.peak + known < room + cap)
    }
}
