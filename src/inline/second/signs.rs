//! What one pass in parts that may end in notes tells of its images and its `%%` (C2-I-074).
use super::entries::EntryTable;
use super::lines::{LineStart, OpenLines};

#[derive(Default)]
pub(in crate::inline) struct PassSigns {
    /// The open images, those of them that opened in front of the first `%%` that no image covers so
    /// far, and the first one that opened behind it.
    openers: usize,
    pub(super) covering: usize,
    pub(super) behind: Option<usize>,
    /// From where on a kept `%%` may stand in an image that is still open, where an earlier read told.
    pub(super) open_from: Option<usize>,
    /// Whether the pass came to a settled comment.
    pub(super) passed_comment: bool,
    /// The last `%%` that the pass met and that is not settled.
    pub(super) met: Option<usize>,
    /// The last `%%` that it took as a comment though it is not settled: another front may keep it.
    pub(super) unsure_to: Option<usize>,
    /// How many `%%` of the earlier passes of the read it has not come to, and those of them that it
    /// read in an atom and that no image covers so far.
    pub(super) before: usize,
    pub(super) hidden_loose: Vec<usize>,
    pub(super) starts: OpenLines,
    pub(super) entries: EntryTable,
    /// The last line start outside every note.
    pub(super) line: Option<LineStart>,
    /// Whether earlier passes did not tell enough of a line start.
    pub(super) is_untold: bool,
    /// Whether the nearer record told of the last one that was asked for.
    pub(super) told_near: bool,
    /// Where one told `open_from`, how many brackets the text behind leaves open.
    pub(super) told_lowest: Option<usize>,
}

impl PassSigns {
    /// `before` are the `%%` that earlier passes of the read kept.
    pub(super) fn new(entries: EntryTable, before: usize) -> Self {
        Self { entries, before, ..Self::default() }
    }

    pub(super) const fn openers(&self) -> usize {
        self.openers
    }

    /// The pass starts where so many images are open.
    pub(in crate::inline) const fn start(&mut self, openers: usize) {
        self.openers = openers;
    }

    pub(in crate::inline) const fn entries(&mut self) -> &mut EntryTable {
        &mut self.entries
    }

    pub(in crate::inline) const fn open_image(&mut self, start: usize) {
        if self.openers == self.covering {
            self.behind = Some(start);
        }
        self.openers += 1;
    }

    pub(in crate::inline) const fn close_image(&mut self) {
        self.openers -= 1;
        if self.openers <= self.covering {
            self.covering = self.openers;
            self.behind = None;
        }
    }

    /// The first `%%` that no image covers so far is another one now.
    pub(in crate::inline) const fn loosen(&mut self) {
        self.covering = self.openers;
        self.behind = None;
    }

    /// An image formed that started at `start`.
    pub(in crate::inline) fn form(&mut self, start: usize) {
        while self.hidden_loose.pop_if(|at| *at > start).is_some() {}
    }

    /// A closing bracket leaves `depth` brackets open, or `None` where none was.
    pub(in crate::inline) fn close(&mut self, depth: Option<usize>) {
        self.starts.close(depth);
    }

    /// A line starts outside every note. `cut_to` is the last `%%` that cut a label.
    pub(in crate::inline) fn start_line(&mut self, line: LineStart, cut_to: Option<usize>) {
        self.line = Some(line);
        if Some(line.at) > cut_to {
            self.starts.start(line);
        }
    }

    /// The `%%` at `at`, which is not settled, is no text here, but may be behind another front that
    /// leaves an image open.
    pub(in crate::inline) fn pass_over(&mut self, at: usize) {
        self.unsure_to = self.unsure_to.max(Some(at));
        self.starts.forget();
    }
}
