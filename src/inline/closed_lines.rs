//! Which lines of a pass no later bracket reaches back into. Where a comment takes the rest of such
//! a line, the entries its text closed stay open below all that follows, which reads as it did.

/// The entries that are open at a place.
#[derive(Clone, Copy, Default)]
pub(super) struct Depth {
    pub(super) brackets: usize,
    /// All entries, the brackets included.
    pub(super) all: usize,
}

/// A line that keeps a `%%`.
#[derive(Clone, Copy)]
pub(super) struct ClosedLine {
    /// The end of the line. An atom over the end of an earlier line makes that line a part of it.
    pub(super) end: usize,
    /// The open brackets at the end.
    brackets: usize,
    /// How many `%%` the pass kept up to the end.
    kept: usize,
    /// The most entries that the text behind a kept `%%` closes and a comment there leaves open.
    pub(super) reopened: usize,
    /// Whether that text leaves entries open that a comment there never opens.
    pub(super) opens: bool,
}

#[derive(Default)]
pub(super) struct ClosedLines {
    /// The lines nothing reached back into so far; their brackets ascend.
    lines: Vec<ClosedLine>,
    /// The `%%` kept so far, and those up to the last line end.
    kept: usize,
    ended: usize,
    /// From the first `%%` kept on the open line on: the most open entries at one, and the fewest
    /// open brackets.
    most: usize,
    fewest: usize,
    /// Whether a note with a kept `%%` in it closed on the open line: where a comment takes that
    /// bracket, the caret pairs on later lines read in another way.
    closes_note: bool,
}

impl ClosedLines {
    pub(super) fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// A `%%` is kept at `depth`.
    pub(super) fn keep(&mut self, depth: Depth) {
        if self.kept == self.ended {
            self.most = 0;
            self.fewest = depth.brackets;
            self.closes_note = false;
        }
        self.most = self.most.max(depth.all);
        self.kept += 1;
    }

    /// The line ends at `end`, in no atom.
    pub(super) fn end(&mut self, end: usize, depth: Depth) {
        if self.kept == self.ended {
            return;
        }
        if self.closes_note {
            self.ended = self.kept;
            return;
        }
        self.lines.push(ClosedLine {
            end,
            brackets: depth.brackets,
            kept: self.kept,
            reopened: self.most.saturating_sub(self.fewest),
            opens: depth.all > self.fewest,
        });
        self.ended = self.kept;
    }

    /// A `]` leaves this many brackets open, or closes none.
    pub(super) fn close(&mut self, left: Option<usize>) {
        if self.kept == 0 {
            return;
        }
        self.fewest = self.fewest.min(left.unwrap_or(0));
        while self.lines.last().is_some_and(|line| left.is_none_or(|left| line.brackets > left)) {
            self.lines.pop();
        }
    }

    /// A note with a kept `%%` in it closed on the open line.
    pub(super) fn close_note(&mut self) {
        self.closes_note = true;
    }

    pub(super) fn forget(&mut self) {
        self.lines.clear();
    }

    /// The line that ends at `end`, when it keeps the `%%` with this number, counted from 0.
    pub(super) fn line_of(&self, number: usize, end: usize) -> Option<ClosedLine> {
        let at = self.lines.partition_point(|line| line.kept <= number);
        self.lines.get(at).copied().filter(|line| line.end == end)
    }
}
