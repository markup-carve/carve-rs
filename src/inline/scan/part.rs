//! A part of a content (C2-I-074): a scan that starts at a line with the entries that are open
//! there, and stops at a line start from which on nothing changes how a `%%` in front reads.
use super::super::note_record::OpenAt;
use super::super::rest_record::{Closer, Front, Rest};
use super::{BKind, Bracket, DepthMark, K, Scanner, Tok};

/// The state of a scan at the start of a line, with no note open.
#[derive(Default, Clone)]
pub(in crate::inline) struct Mark {
    pub(in crate::inline) at: usize,
    brackets: Vec<Bracket>,
    open_delims: Vec<DepthMark>,
    last_star: Option<usize>,
    last_slash: Option<usize>,
    text_notes_gone: usize,
    /// The last `%%` kept in front.
    last_kept: Option<usize>,
}

/// The notes of a mark inside one (C2-I-089).
impl Mark {
    pub(in crate::inline) fn notes(&self) -> impl DoubleEndedIterator<Item = usize> + '_ {
        self.brackets.iter().filter(|bracket| matches!(bracket.kind, BKind::Footnote { .. })).map(|bracket| bracket.start)
    }

    /// What is open here, and above the last note.
    pub(in crate::inline) fn open(&self, cap: usize) -> OpenAt {
        let is_note = |bracket: &Bracket| matches!(bracket.kind, BKind::Footnote { .. });
        let entries = self.brackets.len() + self.open_delims.len() + self.text_notes_gone;
        OpenAt {
            at: self.at,
            depth: self.brackets.len(),
            above: self.brackets.iter().rev().take_while(|bracket| !is_note(bracket)).count(),
            room: cap.saturating_sub(entries),
        }
    }

    /// How many brackets are open above the one at `start`.
    pub(in crate::inline) fn above(&self, start: usize) -> usize {
        self.brackets.iter().rev().take_while(|bracket| bracket.start != start).count()
    }
}

impl Mark {
    pub(in crate::inline) fn end(at: usize) -> Self {
        Self {
            at,
            ..Self::default()
        }
    }

    /// The first offset at which a part that starts here may end: each part copies the open
    /// entries, so it is as long as their number.
    pub(in crate::inline) fn goal(&self) -> usize {
        self.at + self.brackets.len() + self.open_delims.len()
    }
}

impl Scanner<'_, '_, '_> {
    /// Starts at `mark`. Each open bracket gets a token of its own, and one for the `!` in front.
    pub(super) fn start_at(&mut self, mark: &Mark) {
        self.i = mark.at;
        self.brackets.clone_from(&mark.brackets);
        self.open_delims.clone_from(&mark.open_delims);
        self.last_star = mark.last_star;
        self.last_slash = mark.last_slash;
        self.text_notes_gone = mark.text_notes_gone;
        self.alts.last_kept = mark.last_kept;
        for bracket in &mut self.brackets {
            let front = Tok::new(bracket.start, bracket.start, K::Skip);
            self.toks.push(front);
            bracket.tok = self.toks.len();
            match &mut bracket.kind {
                BKind::Image { bang } => {
                    *bang = bracket.tok - 1;
                    self.open_images += 1;
                }
                // Only a pass in parts that may end in notes starts inside one.
                BKind::Footnote { number } => {
                    *number = self.pass_notes.read.len();
                    self.pass_notes.read.push((bracket.start, None));
                    self.notes_open += 1;
                }
                BKind::TextNote => self.text_notes_open += 1,
                BKind::Plain | BKind::Ext => {}
            }
            self.toks.push(Tok::new(bracket.start, bracket.inner, K::Pending));
        }
    }

    /// Stops at this line start when a part ends here.
    pub(super) fn end_part(&mut self) {
        if self.i < self.goal || !self.alts.met_percent {
            return;
        }
        if self.stops_short() || !self.notes_undecided() && (!self.image_undecided() || self.is_apart()) {
            self.end = self.i;
        }
    }

    /// Whether the pass stops in a note that is open here (C2-I-089). The next pass reads a note that
    /// holds a caret pair anew, and where it closes there, nothing behind that matters.
    const fn stops_short(&self) -> bool {
        self.may_stop_short && self.notes_open > 0 && self.pass_notes.caret_in_note
    }

    /// Whether an earlier read tells that nothing behind this line start changes how the part reads.
    fn is_apart(&mut self) -> bool {
        let Some(record) = self.rest.filter(|_| self.images.reads_as_recorded(self.i, &self.alts)) else {
            return false;
        };
        let first_image = self.brackets.iter().position(|bracket| matches!(bracket.kind, BKind::Image { .. }));
        let depth = self.depth();
        let front = Front {
            to_image: self.brackets.len() - first_image.unwrap_or(self.brackets.len()),
            room: self.env.depth_cap.saturating_sub(depth),
        };
        let most = match record.behind(self.i, &front) {
            None => return false,
            Some(Rest::Apart(most)) => most,
            Some(Rest::TakesBrackets(most)) => {
                self.alts.lines.forget();
                most
            }
        };
        self.alts.peak = self.alts.peak.max(depth + most);
        true
    }

    /// A `]` closed a bracket of this kind, or none.
    #[inline]
    pub(super) fn record_closer(&mut self, kind: Option<BKind>) {
        if self.recording.is_none() {
            return;
        }
        let next = self.at(self.i + 1);
        let has_shortcuts = !self.env.link_keys.is_empty();
        if let Some(recording) = &mut self.recording {
            let has_tail = matches!(next, Some(b'(' | b'['));
            let closer = Closer {
                forms: has_tail || has_shortcuts,
                takes_tail: matches!(kind, Some(BKind::Plain | BKind::Image { .. } | BKind::TextNote)),
                has_tail,
            };
            recording.close(self.i, &closer);
        }
    }

    /// Whether an open image may still cover a `%%` that none covers so far.
    fn image_undecided(&self) -> bool {
        self.open_images > 0 && self.alts.loose.is_some()
    }

    fn notes_undecided(&self) -> bool {
        self.notes_open > 0 || self.text_notes_open > 0 || self.notes.covers(self.i)
    }

    pub(super) fn mark(&self) -> Mark {
        if self.end == self.b.len() {
            return Mark::end(self.end);
        }
        Mark { at: self.end, ..self.mark_here() }
    }

    /// How the scan stands now.
    pub(in crate::inline) fn mark_here(&self) -> Mark {
        Mark {
            at: self.i,
            brackets: self.brackets.clone(),
            open_delims: self.open_delims.clone(),
            last_star: self.last_star,
            last_slash: self.last_slash,
            text_notes_gone: self.text_notes_gone,
            last_kept: self.alts.last_kept,
        }
    }
}
