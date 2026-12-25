//! C2-I-074: the line starts of a scan outside every note, each with how far down the rest closes
//! the brackets that are open there. A later scan with the same entries there down to that depth
//! reads the rest alike, so it knows which of its open images form.
use super::open_entries::{EntryTree, Words};
use std::ops::Range;

/// The entries that are open at a line start.
#[derive(Clone, Copy)]
pub(super) struct LineStart {
    pub(super) at: usize,
    /// The open brackets, and those of them below the first image opener.
    pub(super) brackets: usize,
    pub(super) below_images: usize,
    /// How many more entries may be open.
    pub(super) room: usize,
    /// The last entry of the stack, and the words behind it.
    pub(super) top: Option<usize>,
    pub(super) words: Words,
}

/// What the rest does to the images that are open at a line start.
pub(super) struct Forms {
    /// The first one that forms, or `usize::MAX`.
    pub(super) first: usize,
    /// Whether the rest closes a bracket in front of the line at all.
    pub(super) closes: bool,
}

/// The line starts from `first` on, up to the next run, behind which the rest closes the brackets
/// down to the same depth: the brackets that stay open, or `None` where it closes one more.
struct Run {
    first: usize,
    left: Option<usize>,
}

#[derive(Default)]
pub(super) struct OpenLines {
    starts: Vec<LineStart>,
    runs: Vec<Run>,
    /// Where the scan ended, and whether that is the end of the content.
    end: usize,
    whole: bool,
    /// The most entries that were open where the scan read an opener.
    peak: usize,
    depth_cap: usize,
    /// Per image that formed, in the order of their ends: its end, and the first opener of it and
    /// of those behind it.
    formed: Vec<(usize, usize)>,
    /// What stands in front of this offset may read in another way now.
    holds_from: usize,
}

impl OpenLines {
    pub(super) fn start(&mut self, line: LineStart) {
        self.runs.push(Run {
            first: self.starts.len(),
            left: Some(line.brackets),
        });
        self.starts.push(line);
    }

    /// A `]` leaves this many brackets open, or closes none.
    pub(super) fn close(&mut self, left: Option<usize>) {
        let mut first = None;
        while let Some(run) = self.runs.pop_if(|run| run.left > left) {
            first = Some(run.first);
        }
        if let Some(first) = first {
            self.runs.push(Run { first, left });
        }
    }

    pub(super) fn forget(&mut self) {
        self.starts.clear();
        self.runs.clear();
    }

    /// The scan ended at `end`, and `formed` holds the alt texts of its images.
    pub(super) fn finish(&mut self, end: usize, whole: bool, (peak, depth_cap): (usize, usize), formed: &[Range<usize>]) {
        self.end = end;
        self.whole = whole;
        self.peak = peak;
        self.depth_cap = depth_cap;
        self.formed = formed.iter().map(|alt| (alt.end, alt.start)).collect();
        let mut first = usize::MAX;
        for (_, opener) in self.formed.iter_mut().rev() {
            first = first.min(*opener);
            *opener = first;
        }
    }

    /// Which images in front of `line` form behind it. `None` where the scan does not tell: the
    /// entries that the rest closes are others, there is other room (C2-I-118), or the scan ended
    /// before each of those images closed.
    fn forms(&self, line: &LineStart, tree: &EntryTree) -> Option<Forms> {
        if line.at < self.holds_from {
            return None;
        }
        let number = self.starts.binary_search_by_key(&line.at, |start| start.at).ok()?;
        let known = self.starts.get(number)?;
        let run = self.runs.partition_point(|run| run.first <= number).checked_sub(1)?;
        let left = self.runs.get(run)?.left;
        let closed = known.brackets.saturating_sub(left.unwrap_or(0));
        if !self.has_same_room(known, line.room)
            || known.words != line.words
            || !self.whole && line.brackets.saturating_sub(closed) > line.below_images
            || left.is_none() && known.brackets != line.brackets
        {
            return None;
        }
        if !tree.is_alike(line.top, known.top, closed, left.is_none()) {
            return None;
        }
        let behind = self.formed.partition_point(|&(end, _)| end < line.at);
        let opener = self.formed.get(behind).map(|&(_, opener)| opener);
        Some(Forms {
            first: opener.filter(|&opener| opener < line.at).unwrap_or(usize::MAX),
            closes: closed > 0 || left.is_none(),
        })
    }

    /// As much room as the scan had, or enough for all that it opened where it found room for every
    /// opener.
    const fn has_same_room(&self, known: &LineStart, room: usize) -> bool {
        room == known.room || self.peak < self.depth_cap && self.peak + known.room < room + self.depth_cap
    }
}

/// What the scans of a content that is read in parts tell of its line starts: the last one that
/// came to the end, and the one that came furthest since, or a later one that these two did not
/// tell enough.
#[derive(Default)]
pub(super) struct LineRecords {
    whole: OpenLines,
    near: OpenLines,
}

impl LineRecords {
    /// Keeps the lines of a scan whose notes are settled. `untold` is whether it asked for more
    /// than the records tell.
    pub(super) fn finish(&mut self, lines: OpenLines, untold: bool) {
        if lines.whole {
            self.whole = lines;
        } else if untold || lines.end > self.near.end {
            self.near = lines;
        }
    }

    pub(super) fn hold_from(&mut self, at: usize) {
        for lines in [&mut self.whole, &mut self.near] {
            lines.holds_from = lines.holds_from.max(at);
        }
    }

    pub(super) fn forms(&self, line: &LineStart, tree: &EntryTree) -> Option<Forms> {
        self.whole.forms(line, tree).or_else(|| self.near.forms(line, tree))
    }
}
