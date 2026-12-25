//! A part of a content (C2-I-074): a scan that starts at a line with the entries that are open
//! there, and stops at a line start from which on nothing changes how a `%%` in front reads.
use super::super::open_entries::{BracketSort, Entry, EntryTree, Words};
use super::super::open_lines::{LineRecords, LineStart, OpenLines};
use super::super::rest_record::{Closer, Front, Rest, RestRecord};
use super::{BKind, Bracket, DepthMark, K, Scanner, Tok};

/// A part may be shorter than the number of entries that it copies by this factor.
const ENTRIES_PER_BYTE: usize = 32;

/// What the earlier reads of a content tell of the lines behind a part.
#[derive(Clone, Copy)]
pub(in crate::inline) struct KnownRest<'m> {
    pub(in crate::inline) rest: Option<&'m RestRecord>,
    pub(in crate::inline) lines: &'m LineRecords,
    /// Whether a part may end inside notes that stay open.
    pub(in crate::inline) in_notes: bool,
    /// Whether the first pass may stop short in a note.
    pub(in crate::inline) may_stop_short: bool,
}

/// What the scan of a part keeps of its own lines, next to that.
pub(super) struct InPart<'r> {
    known: KnownRest<'r>,
    entries: &'r mut EntryTree,
    pub(super) lines: OpenLines,
    /// The last line start outside every note.
    line: Option<LineStart>,
}

impl<'r> InPart<'r> {
    pub(super) fn new(known: KnownRest<'r>, entries: &'r mut EntryTree) -> Self {
        Self {
            known,
            entries,
            lines: OpenLines::default(),
            line: None,
        }
    }
}

/// The state of a scan at the start of a line, with no note open that may close.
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

impl Mark {
    pub(super) fn end(at: usize) -> Self {
        Self {
            at,
            ..Self::default()
        }
    }

    /// The first offset at which a part that starts here may end: each part copies the open
    /// entries, so its length grows with their number.
    pub(in crate::inline) fn goal(&self) -> usize {
        self.at + (self.brackets.len() + self.open_delims.len()) / ENTRIES_PER_BYTE
    }

    /// The starts of the notes that are text and open here.
    pub(in crate::inline) fn text_notes(&self) -> impl Iterator<Item = usize> {
        let notes = self.brackets.iter().filter(|bracket| bracket.kind == BKind::TextNote);
        notes.map(|note| note.start)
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
            if let BKind::Image { bang } = &mut bracket.kind {
                *bang = bracket.tok - 1;
                self.alts.open_image(bracket.start);
            }
            self.text_notes_open += usize::from(bracket.kind == BKind::TextNote);
            self.toks.push(Tok::new(bracket.start, bracket.inner, K::Pending));
        }
    }

    /// A line starts here.
    pub(super) fn start_line(&mut self) {
        if self.in_part.is_none() {
            return;
        }
        let is_outside = !self.notes_undecided();
        if is_outside {
            self.keep_line();
        }
        if self.i < self.goal {
            return;
        }
        let ends = if is_outside {
            self.holds_something() && (!self.alts.is_undecided() || self.is_apart())
        } else {
            self.ends_in_notes()
        };
        if ends {
            self.end = self.i;
        }
    }

    /// A part may end in a line too, but there no earlier read tells of the entries that are open.
    pub(super) fn end_in_line(&mut self) {
        if self.i >= self.goal && self.i < self.end && self.ends_alone() {
            self.end = self.i;
        }
    }

    /// Whether nothing behind this place changes how the part reads, whatever stands there.
    fn ends_alone(&self) -> bool {
        if self.notes_undecided() {
            self.ends_at_comment()
        } else {
            self.holds_something() && !self.alts.is_undecided()
        }
    }

    /// Whether the part took or may take another read.
    const fn holds_something(&self) -> bool {
        self.alts.met_percent || self.pass_notes.caret_in_note || !self.notes.is_first_pass()
    }

    /// Whether the first pass may stop here though a note is open: at a `%%` that is a comment
    /// whatever follows, while no caret pair stands in the note.
    const fn ends_at_comment(&self) -> bool {
        self.notes.is_first_pass()
            && self.images.may_record()
            && !self.pass_notes.caret_in_note
            && self.alts.is_settled()
    }

    /// Whether the first pass may stop at this line start though a note is open: as in
    /// `ends_at_comment`, where an earlier read tells that every open note stays open, or short. The
    /// later passes find which of them are text.
    fn ends_in_notes(&mut self) -> bool {
        if self.ends_at_comment() {
            return true;
        }
        self.stays_in_notes() || self.stops_short()
    }

    /// Whether an earlier read tells that every note which is open here stays open.
    fn stays_in_notes(&mut self) -> bool {
        if !self.notes.is_first_pass() || !self.images.may_record() {
            return false;
        }
        let room = self.env.depth_cap.saturating_sub(self.depth());
        let rest = self.in_part.as_ref().map(|part| part.known).filter(|known| known.in_notes);
        let stays_open = rest.and_then(|known| known.rest).is_some_and(|rest| rest.stays_open(self.i, room));
        self.pass_notes.caret_in_note |= stays_open;
        stays_open
    }

    fn stops_short(&mut self) -> bool {
        self.pass_notes.stopped_short = self.notes.is_first_pass()
            && self.pass_notes.caret_in_note
            && self.notes_open > 0
            && self.in_part.as_ref().is_some_and(|part| part.known.may_stop_short);
        self.pass_notes.stopped_short
    }

    /// Records the entries that are open at this line start.
    fn keep_line(&mut self) {
        let Some(part) = &mut self.in_part else {
            return;
        };
        let count = self.brackets.len() - self.text_notes_open;
        let is_text = |bracket: &&Bracket| bracket.kind != BKind::TextNote;
        let line = LineStart {
            at: self.i,
            brackets: count,
            below_images: self
                .brackets
                .iter()
                .filter(is_text)
                .position(|bracket| matches!(bracket.kind, BKind::Image { .. }))
                .unwrap_or(usize::MAX),
            room: self
                .env
                .depth_cap
                .saturating_sub(self.brackets.len() + self.open_delims.len() + self.text_notes_gone),
            top: open_stack(part.entries, &self.brackets, &self.open_delims),
            words: words(level(&self.open_delims, &self.brackets), self.last_star, self.last_slash),
        };
        part.line = Some(line);
        if !self.alts.cuts_behind(self.i) {
            part.lines.start(line);
        }
    }

    /// A `]` leaves this many brackets open, the notes that are text left out, or closes none.
    pub(super) fn close_line(&mut self, left: Option<usize>) {
        if let Some(part) = &mut self.in_part {
            part.lines.close(left);
        }
    }

    /// The `%%` at `at` is no text here, but may be once a line above is settled.
    pub(super) fn doubt_percent(&mut self, at: usize) {
        self.alts.doubt(at);
        if let Some(recording) = &mut self.recording {
            recording.vary(at);
        }
        if let Some(part) = &mut self.in_part {
            part.lines.forget();
        }
    }

    /// Whether an earlier read tells that nothing behind this line start changes how the part reads.
    fn is_apart(&mut self) -> bool {
        self.images.reads_as_recorded(self.i, &self.alts) && (self.forms_none() || self.rest_is_apart())
    }

    /// Whether an earlier scan had the same entries open here, and no image over the loose `%%`
    /// formed behind.
    fn forms_none(&mut self) -> bool {
        let Some(part) = &self.in_part else {
            return false;
        };
        let line = part.line.filter(|line| line.at == self.i);
        let Some(forms) = line.and_then(|line| part.known.lines.forms(&line, part.entries)) else {
            self.alts.untold = true;
            return false;
        };
        if self.alts.loose.is_some_and(|loose| forms.first < loose) {
            return false;
        }
        self.alts.open_from = Some(forms.first);
        if forms.closes {
            self.alts.lines.forget();
        }
        true
    }

    fn rest_is_apart(&mut self) -> bool {
        let Some(record) = self.in_part.as_ref().and_then(|part| part.known.rest) else {
            return false;
        };
        let is_image = |bracket: &Bracket| matches!(bracket.kind, BKind::Image { .. });
        let to_image = self.brackets.iter().skip_while(|bracket| !is_image(bracket));
        let depth = self.depth();
        let front = Front {
            to_image: to_image.filter(|bracket| bracket.kind != BKind::TextNote).count(),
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

    /// Whether a note is open that may close, or one that is text spans this place.
    fn notes_undecided(&self) -> bool {
        let in_notes = self.in_part.as_ref().is_some_and(|part| part.known.in_notes);
        self.notes_open > 0 || !in_notes && self.text_notes_open > 0 || self.notes.covers(self.i)
    }

    pub(super) fn mark(&self) -> Mark {
        if self.end == self.b.len() {
            return Mark::end(self.end);
        }
        Mark {
            at: self.end,
            brackets: self.brackets.clone(),
            open_delims: self.open_delims.clone(),
            last_star: self.last_star,
            last_slash: self.last_slash,
            text_notes_gone: self.text_notes_gone,
            last_kept: self.alts.last_kept,
        }
    }
}

/// The delimiters above the last bracket.
fn level<'d>(delims: &'d [DepthMark], brackets: &[Bracket]) -> &'d [DepthMark] {
    let base = brackets.last().map_or(0, |bracket| bracket.delim_base);
    delims.get(base..).unwrap_or(&[])
}

/// The places of the last marks between words among the delimiters of their bracket.
fn words(level: &[DepthMark], star: Option<usize>, slash: Option<usize>) -> Words {
    let place = |word: Option<usize>| word.map(|word| level.partition_point(|delim| delim.at < word));
    Words {
        star: place(star),
        slash: place(slash),
    }
}

/// The open entries as one stack; returns its top.
fn open_stack(tree: &mut EntryTree, brackets: &[Bracket], delims: &[DepthMark]) -> Option<usize> {
    tree.start_stack();
    let mut base = 0;
    for bracket in brackets {
        let level = delims.get(base..bracket.delim_base).unwrap_or(&[]);
        add_delimiters(tree, level);
        base = bracket.delim_base;
        let words = words(level, bracket.last_star, bracket.last_slash);
        let sort = match bracket.kind {
            BKind::TextNote => {
                tree.add(Entry::TextNote { words });
                continue;
            }
            BKind::Plain => BracketSort::Plain,
            BKind::Image { .. } => BracketSort::Image,
            BKind::Footnote { .. } => BracketSort::Footnote,
            BKind::Ext => BracketSort::Ext,
        };
        tree.add(Entry::Bracket {
            start: bracket.start,
            sort,
            words,
        });
    }
    add_delimiters(tree, delims.get(base..).unwrap_or(&[]));
    tree.top()
}

fn add_delimiters(tree: &mut EntryTree, level: &[DepthMark]) {
    for delim in level {
        tree.add(Entry::Delimiter {
            mark: delim.mark,
            braced: delim.braced,
        });
    }
}
