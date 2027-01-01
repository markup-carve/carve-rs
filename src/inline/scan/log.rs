//! What a scan logs for the lint of comments in labels (C2-I-077).
use super::super::atoms::Label;
use super::super::label_comments::closers;
use super::{BKind, Bracket, Bufs, Scanner};
use crate::pair_marks::escaped;

/// C2-I-118: the entries open at the start of a line.
pub struct OpenStack {
    pub at: usize,
    pub count: usize,
    /// Text that opens the same entries again.
    pub openers: String,
}

/// A label that a line comment left unclosed (C2-I-077).
pub struct CutLabel {
    pub comment: usize,
    /// Where the text of the label starts.
    pub inner: usize,
    /// Whether it is the label of an image.
    pub of_image: bool,
}

/// What the last pass over a content read.
#[derive(Default)]
pub struct ContentLog {
    /// The open entries at line starts.
    pub stacks: Vec<OpenStack>,
    /// In source order, by comment and by label.
    pub cuts: Vec<CutLabel>,
    /// The openers of atoms that found no closer in front of a comment-only line (C2-B-138).
    pub barred: Vec<usize>,
    /// The last line comment so far.
    last_comment: Option<usize>,
    /// The `[^` whose label a comment cut and that no `]` behind would close as brackets.
    cut_carets: Vec<TextOpener>,
    /// The comment that cut the last one, and whether its text holds a `]`.
    cutter: Option<(usize, bool)>,
}

/// What all passes over an excerpt found open at its end.
#[derive(Default)]
pub struct AtomLog {
    /// Each opener of an atom that found no closer in one of the passes, and one of a label.
    pub unclosed: Vec<usize>,
    /// The first note or image that stood open at the end of one of the passes.
    pub open: Option<usize>,
    /// Whether an image did, which would take the comments in it as text.
    pub has_open_image: bool,
    has_open_label: bool,
}

/// The least distance of two logged stacks. A stack holds at most as many entries as the cap, so
/// the log stays linear.
const STACK_GAP: usize = 256;

/// At most this many notes that are text, and as many cut labels, are opened again in a logged stack.
const MOST_TEXTS: usize = 8;

/// The opener of something that is text in the last pass, and its place.
type TextOpener = (usize, &'static str);

/// Opens a note that closes again while the caret pair in it opens, and stays open as soon as that is a
/// bracket. It takes two more entries for that.
const CLOSED_AT_FIRST: &str = "^[[^a[b]]a ";

/// Opens a label that a comment cuts. The `]` in the other one closes it where an image takes the
/// comment as alt text.
const CUT_CARET: &str = "[^a %%\na ";
const CUT_CARET_WITH_CLOSER: &str = "[^a %% ]\na ";

impl Bufs {
    pub fn with_log() -> Self {
        Self { log: Some(ContentLog::default()), ..Self::default() }
    }

    pub fn with_atom_log() -> Self {
        Self { atoms: Some(AtomLog::default()), ..Self::default() }
    }
}

impl Scanner<'_, '_, '_> {
    /// The atom that starts at `opener` has no closer.
    pub(super) fn log_unclosed(&mut self, opener: usize) {
        if let Some(log) = &mut self.atoms {
            log.unclosed.push(opener);
        }
        if let Some(log) = &mut self.log
            && self.memo.atom_limit(self.t, opener) < self.t.len()
        {
            log.barred.push(opener);
        }
    }

    /// The pass came to the end of the content.
    pub(super) fn log_open(&mut self) {
        let Some(log) = &mut self.atoms else {
            return;
        };
        log.has_open_image |= self.open_images > 0;
        let mut open = self.brackets.iter();
        let first = open.find(|entry| matches!(entry.kind, BKind::Footnote { .. } | BKind::Image { .. }));
        if let Some(entry) = first {
            log.open = Some(log.open.map_or(entry.start, |start| start.min(entry.start)));
        }
    }

    pub(super) fn log_comment(&mut self, at: usize) {
        if let Some(log) = &mut self.log {
            log.last_comment = Some(at);
        }
    }

    /// The label with its text from `inner` on was read.
    pub(super) fn log_label(&mut self, label: &Label, inner: usize, of_image: bool) {
        match *label {
            Label::Unclosed(comment) => {
                if let Some(log) = &mut self.log {
                    log.cuts.push(CutLabel { comment, inner, of_image });
                    if self.b.get(inner - 1) == Some(&b'^') {
                        let known = log.cutter.filter(|cutter| cutter.0 == comment);
                        let (_, has_closer) = *log.cutter.insert(known.unwrap_or_else(|| {
                            let text = self.t.get(comment..).and_then(|rest| rest.lines().next());
                            (comment, text.is_some_and(|text| closers(text).next().is_some()))
                        }));
                        let opener = if has_closer { CUT_CARET_WITH_CLOSER } else { CUT_CARET };
                        log.cut_carets.push((inner - 2, opener));
                    }
                }
            }
            Label::End => {
                // Where one finds no `]`, none behind it does.
                if let Some(log) = self.atoms.as_mut().filter(|log| !log.has_open_label) {
                    log.has_open_label = true;
                    log.unclosed.push(inner - 1);
                }
            }
            Label::Ok(..) => {}
        }
    }

    /// Where a caret pair is an ordinary bracket, the `]` here closes the cut label in front of it.
    pub(super) fn log_closer(&mut self) {
        let Some(log) = &mut self.log else {
            return;
        };
        let top = self.brackets.iter().rfind(|entry| entry.kind != BKind::TextNote);
        log.cut_carets.pop_if(|cut| top.is_none_or(|top| top.start < cut.0));
    }

    pub(super) fn log_stack(&mut self) {
        let Some(log) = &self.log else {
            return;
        };
        if log.stacks.last().is_some_and(|last| self.i < last.at + STACK_GAP) {
            return;
        }
        let stack = OpenStack {
            at: self.i,
            count: self.depth(),
            openers: self.openers(),
        };
        if let Some(log) = &mut self.log {
            log.stacks.push(stack);
        }
    }

    /// Text that opens the open entries again, in their order, and what is text in the last pass but
    /// may take an entry in a second read. No closer takes the braced mark that stands for a text note
    /// which is gone.
    fn openers(&self) -> String {
        let mut out = "{=a ".repeat(self.text_notes_gone);
        let (texts, around) = self.text_openers();
        let mut texts = texts.into_iter().peekable();
        let mut from = 0;
        let mut in_note = false;
        for bracket in &self.brackets {
            while let Some((_, opener)) = texts.next_if(|text| text.0 < bracket.start) {
                out.push_str(opener);
            }
            let words = [("x*y ", bracket.last_star), ("x/y ", bracket.last_slash)];
            self.reopen_marks(from..bracket.delim_base, words, &mut out);
            from = bracket.delim_base;
            let is_plain = !in_note && around.is_none_or(|note| bracket.start < note);
            out.push_str(self.opener(bracket, is_plain));
            in_note |= matches!(bracket.kind, BKind::Footnote { .. });
        }
        out.extend(texts.map(|(_, opener)| opener));
        let words = [("x*y ", self.last_star), ("x/y ", self.last_slash)];
        self.reopen_marks(from..self.open_delims.len(), words, &mut out);
        out
    }

    /// Opens `bracket` again. In a note that may close, the bracket of a caret pair is ordinary, but
    /// the first pass opens a label or a note there. Behind such a note it stays one: it `is_plain`.
    fn opener(&self, bracket: &Bracket, is_plain: bool) -> &'static str {
        match bracket.kind {
            BKind::Plain if is_plain => "[a ",
            BKind::Plain if self.at(bracket.inner) == Some(b'^') => {
                let comment = self.log.as_ref().and_then(|log| log.last_comment);
                if comment > Some(bracket.start) { CUT_CARET } else { "[^a " }
            }
            BKind::Plain => {
                let caret = bracket.start.checked_sub(1).filter(|&at| self.at(at) == Some(b'^'));
                if caret.is_some_and(|at| !escaped(self.t, at)) { "^[a " } else { "[a " }
            }
            BKind::Image { .. } => "![a ",
            BKind::Footnote { .. } if self.closed_at_first(bracket.start) => CLOSED_AT_FIRST,
            BKind::Footnote { .. } | BKind::TextNote => "^[a ",
            BKind::Ext => ":x[a ",
        }
    }

    /// Whether the note at `start` closed in front while its caret pairs opened.
    fn closed_at_first(&self, start: usize) -> bool {
        let closed = self.notes.first_end(start).is_some_and(|end| end <= self.i);
        closed && self.depth() + 2 <= self.env.depth_cap
    }

    /// Opens again what takes no entry in the last pass, as far as there is room: the notes that are
    /// text because of a caret pair in them, and behind the first open entry the labels that a comment
    /// cut. Also gives the first note in which caret pairs are still ordinary here.
    fn text_openers(&self) -> (Vec<TextOpener>, Option<usize>) {
        let room = self.env.depth_cap.saturating_sub(self.depth());
        let notes = self.notes.closed_texts(self.i, room.min(MOST_TEXTS));
        let around = notes.iter().find(|note| note.1 > self.i).map(|note| note.0);
        // Where a note closed in front while its caret pairs opened, this text does so too, and leaves
        // it open as soon as they are brackets. It takes two more entries for that.
        let has_room = notes.len() + 2 <= room;
        let mut texts: Vec<TextOpener> = notes
            .into_iter()
            .filter(|note| has_room || note.1 > self.i)
            .map(|(start, end)| (start, if end > self.i { "^[a " } else { CLOSED_AT_FIRST }))
            .collect();
        let first_text = texts.first().map(|text| text.0);
        let first = self.brackets.first().map(|bracket| bracket.start).into_iter().chain(first_text).min();
        if let (Some(log), Some(first)) = (&self.log, first) {
            let most = room.saturating_sub(texts.len() + 2).min(MOST_TEXTS);
            let cuts = log.cut_carets.iter().rev().take(most).take_while(|cut| cut.0 > first);
            texts.extend(cuts);
            texts.sort_unstable();
        }
        (texts, around)
    }

    /// The marks of one bracket. The last mark between two word characters decides which marks a
    /// closer removes (`close_depth_bare`), so it is written at its place.
    fn reopen_marks(
        &self,
        range: std::ops::Range<usize>,
        words: [(&str, Option<usize>); 2],
        out: &mut String,
    ) {
        let mut from = 0;
        let mut words_until = |until: usize, out: &mut String| {
            for (word, at) in words {
                if at.is_some_and(|at| from <= at && at < until) {
                    out.push_str(word);
                }
            }
            from = until;
        };
        for mark in self.open_delims.get(range).unwrap_or(&[]) {
            words_until(mark.at, out);
            if mark.braced {
                out.push('{');
            }
            out.push(mark.mark);
            out.push_str("a ");
        }
        words_until(usize::MAX, out);
    }
}
