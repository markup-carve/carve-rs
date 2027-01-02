//! What a scan logs for the lint of comments in labels (C2-I-077).
use super::super::atoms::{Label, code_span};
use super::{BKind, Bracket, Bufs, Scanner};
use crate::hash::{AddrMap, AddrSet};
use crate::pair_marks::escaped;
use std::borrow::Cow;
use std::ops::Range;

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
    /// The `[` that would stand open if each caret pair were an ordinary bracket.
    ordinary: Vec<TextOpener>,
    /// Where the bracket at each `[` closed in the first pass over the notes.
    first_ends: AddrMap<usize, usize>,
    /// The `[` of a `^[` that a caret makes one.
    note_brackets: AddrSet<usize>,
    /// The comment that cut the last label, and what opens such a label again.
    cutter: Option<(usize, String)>,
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

/// At most this many notes that are text are opened again in a logged stack, and this many brackets that
/// take an entry only in a second read.
const MOST_TEXTS: usize = 8;
const MOST_ORDINARY: usize = 32;

/// How many brackets of a comment are replayed, and how far behind a label an atom in it is followed.
const MOST_REPLAYED: usize = 16;
const ATOM_REACH: usize = 256;

/// The opener of something that is text in the last pass, and its place.
type TextOpener = (usize, Cow<'static, str>);

/// Opens a bracket that closes again while the caret pair in it opens, and stays open as soon as that is
/// one too. It takes two more entries for that.
const CLOSED_NOTE: &str = "^[[^a[b]]a ";
const CLOSED_PAIR: &str = "[[^a[b]]a ";
const CLOSED_IMAGE: &str = "![[^a[b]]a ";
const CLOSED_EXTENSION: &str = ":x[[^a[b]]a ";

/// Opens a label with a `[` in it: as brackets, one stays open.
const LABEL: &str = "[^a[b]a ";

/// The same for a label whose `]` stands in an atom that opens in it: as a bracket it stays open.
const LABEL_OVER_CODE: &str = "[^a` ]`a ";
const LABEL_OVER_COMMENT: &str = "[^a{% ]%}a ";
const LABEL_OVER_EDITORIAL: &str = "[^a{# ]#}a ";

/// Opens a label that a comment cuts.
const CUT_CARET: &str = "[^a %%\na ";

impl ContentLog {
    /// The log for the next pass over the same content.
    pub(super) fn next_pass(self, is_first: bool) -> Self {
        let first_ends = if is_first { AddrMap::default() } else { self.first_ends };
        Self { first_ends, ..Self::default() }
    }

    /// Opens a label again that the comment cuts. Where an image takes the comment as alt text, its
    /// brackets pair, so they stand in it here too.
    fn cut_opener(&mut self, text: &str, comment: usize) -> String {
        if let Some((_, opener)) = self.cutter.as_ref().filter(|cutter| cutter.0 == comment) {
            return opener.clone();
        }
        let line = text.get(comment..).and_then(|rest| rest.lines().next()).unwrap_or("");
        let brackets = line.match_indices(['[', ']']).filter(|&(at, _)| !escaped(line, at));
        let brackets: String = brackets.take(MOST_REPLAYED).map(|(_, bracket)| bracket).collect();
        let opener = format!("[^a %% {brackets}\na ");
        self.cutter = Some((comment, opener.clone()));
        opener
    }
}

impl Bufs {
    pub fn with_log() -> Self {
        Self { log: Some(ContentLog::default()), ..Self::default() }
    }

    pub fn with_atom_log() -> Self {
        Self { atoms: Some(AtomLog::default()), ..Self::default() }
    }
}

/// Opens a bracket that closed in front at first. The `[` of a caret pair `is_note`.
const fn closed_opener(kind: BKind, is_note: bool) -> &'static str {
    match kind {
        BKind::Plain if is_note => CLOSED_NOTE,
        BKind::Plain => CLOSED_PAIR,
        BKind::Image { .. } => CLOSED_IMAGE,
        BKind::Footnote { .. } | BKind::TextNote => CLOSED_NOTE,
        BKind::Ext => CLOSED_EXTENSION,
    }
}

/// The first atom that opens in `label` and runs over its `]`: what opens the label again, and where in
/// the label the atom starts.
fn atom_over(text: &str, label: Range<usize>) -> Option<(&'static str, usize)> {
    let reach = (label.end + ATOM_REACH).min(text.len());
    let near = (0..4).find_map(|back| text.get(label.start..reach.checked_sub(back)?))?;
    let len = label.len();
    let mut at = 0;
    for _ in 0..MOST_REPLAYED {
        let opener = at + near.get(at..len)?.find(['`', '{'])?;
        let atom = if escaped(near, opener) { None } else { near.get(opener..).and_then(atom_at) };
        at = match atom {
            Some((end, replayed)) if opener + end > len => return Some((replayed, opener)),
            Some((end, _)) => opener + end,
            None => opener + 1,
        };
    }
    None
}

/// The length of the atom that `text` starts with, and what opens a label again that it runs over.
fn atom_at(text: &str) -> Option<(usize, &'static str)> {
    if text.starts_with('`') {
        let span = code_span(text, 0);
        return span.closed.then_some((span.end, LABEL_OVER_CODE));
    }
    let (content, closer, opener) = match text.strip_prefix("{%") {
        Some(content) => (content, "%}", LABEL_OVER_COMMENT),
        None => (text.strip_prefix("{#")?, "#}", LABEL_OVER_EDITORIAL),
    };
    Some((content.find(closer)? + 4, opener))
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
        // Where one finds no `]`, none behind it does.
        if let Some(log) = self.atoms.as_mut().filter(|log| !log.has_open_label)
            && matches!(label, Label::End)
        {
            log.has_open_label = true;
            log.unclosed.push(inner - 1);
        }
        let Some(log) = &mut self.log else {
            return;
        };
        let is_caret = self.b.get(inner - 1) == Some(&b'^');
        match *label {
            Label::Unclosed(comment) => {
                log.cuts.push(CutLabel { comment, inner, of_image });
                if is_caret {
                    let opener = log.cut_opener(self.t, comment);
                    log.ordinary.push((inner - 2, opener.into()));
                }
            }
            Label::Ok(close, _) if is_caret => {
                let text = self.t.get(inner..close).unwrap_or("");
                let over = atom_over(self.t, inner..close);
                let (opener, shown) = over.unwrap_or((LABEL, text.len()));
                log.ordinary.push((inner - 2, opener.into()));
                // Without a key the scan reads on behind the `[`.
                if !text.trim().is_empty() {
                    let openers = text.match_indices('[').filter(|&(at, _)| at < shown && !escaped(text, at));
                    log.ordinary.extend(openers.map(|(at, _)| (inner + at, CLOSED_PAIR.into())));
                    if over.is_none() {
                        log.ordinary.pop();
                    }
                }
            }
            _ => {}
        }
    }

    /// The bracket with its text from `inner` on was pushed.
    pub(super) fn log_opener(&mut self, inner: usize, kind: BKind) {
        if kind == BKind::TextNote || self.log.is_none() {
            return;
        }
        let caret = inner.checked_sub(2).filter(|&at| self.at(at) == Some(b'^'));
        let is_note = kind == BKind::Plain && caret.is_some_and(|at| !escaped(self.t, at));
        let opener = closed_opener(kind, is_note);
        if let Some(log) = &mut self.log {
            if is_note {
                log.note_brackets.insert(inner - 1);
            }
            log.ordinary.push((inner - 1, opener.into()));
        }
    }

    /// The scan came to a `]` that stands in no atom.
    pub(super) fn log_closer(&mut self) {
        let Some(log) = &mut self.log else {
            return;
        };
        log.ordinary.pop();
        let top = self.brackets.iter().rfind(|entry| entry.kind != BKind::TextNote);
        if let Some(top) = top.filter(|_| self.notes.is_first_pass()) {
            log.first_ends.insert(top.inner - 1, self.i + 1);
        }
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
                out.push_str(&opener);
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
    /// the first pass opens a label or a note there. Behind such a note `[^` stays one: it `is_plain`.
    fn opener(&self, bracket: &Bracket, is_plain: bool) -> &'static str {
        let log = self.log.as_ref();
        let first_end = log.and_then(|log| log.first_ends.get(&(bracket.inner - 1)));
        let is_note = log.is_some_and(|log| log.note_brackets.contains(&(bracket.inner - 1)));
        let has_room = self.depth() + 2 <= self.env.depth_cap;
        if has_room && first_end.is_some_and(|&end| end <= self.i) {
            return closed_opener(bracket.kind, is_note);
        }
        match bracket.kind {
            BKind::Plain if is_note => "^[a ",
            BKind::Plain if !is_plain && self.at(bracket.inner) == Some(b'^') => {
                let comment = log.and_then(|log| log.last_comment);
                if comment > Some(bracket.start) { CUT_CARET } else { "[^a " }
            }
            BKind::Plain => "[a ",
            BKind::Image { .. } => "![a ",
            BKind::Footnote { .. } | BKind::TextNote => "^[a ",
            BKind::Ext => ":x[a ",
        }
    }

    /// Opens again what takes no entry in the last pass, as far as there is room: the notes that are
    /// text because of a caret pair in them, and behind the first open entry the brackets that stand open
    /// only if caret pairs are ordinary. Also gives the first note in which caret pairs are still ordinary here.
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
            .map(|(start, end)| (start, if end > self.i { "^[a " } else { CLOSED_NOTE }.into()))
            .collect();
        let first_text = texts.first().map(|text| text.0);
        let first = self.brackets.first().map(|bracket| bracket.start).into_iter().chain(first_text).min();
        if let (Some(log), Some(first)) = (&self.log, first) {
            let most = room.saturating_sub(texts.len() + 2).min(MOST_ORDINARY);
            let is_open = |at| self.brackets.binary_search_by_key(&at, |entry| entry.inner - 1).is_ok();
            let behind = log.ordinary.iter().rev().take_while(|opener| opener.0 > first);
            texts.extend(behind.filter(|opener| !is_open(opener.0)).take(most).cloned());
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
