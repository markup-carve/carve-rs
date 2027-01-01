//! Step one and two of the scan (C2-I-004): atoms and the bracket stack, in
//! one left-to-right pass. Delimiters are only recorded here; they pair in
//! `delim.rs` once every bracket construct is settled (C2-I-007).

use super::atoms::{self, Angle, Label};
use super::content::Content;
use super::token::{Delim, K, Kind, LinkTarget, Sort, Tok};
use super::{ContentKind, Env, Join};
use crate::ast::{
    Autolink, Code, Comment, CommentForm, CriticComment, FootnoteRef, Image, ImageRefForm,
    LinkRefForm, LiteralInline, Math, Mention, Node, RawInline, Symbol, Tag, Xref, XrefNamespace,
};
use crate::chars::{ByteSet, fold_label, is_flank_space, is_joining, is_word};
use crate::tables;
use super::note_passes::{Notes, PassNotes};
use super::note_record::BracketReading;
use super::rest_record::{RestReading, RestRecord};
use super::alt_images::{AltImages, AltRead};
use super::closed_lines::Depth;
use super::text_memo::TextMemo;

mod notes;
mod part;

pub(super) use part::Mark;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BKind {
    Plain,
    /// `![`; `bang` is the token of the `!`.
    Image {
        bang: usize,
    },
    /// `number` is its place in `PassNotes::read`.
    Footnote {
        number: usize,
    },
    /// C2-I-089: a settled `^[` that never closes, read as text. It keeps
    /// its depth and delimiter floor (C2-I-118) but no `]` closes it.
    TextNote,
    /// The name stands between the `:` and the `[`.
    Ext,
}

#[derive(Clone)]
struct Bracket {
    tok: usize,
    kind: BKind,
    /// Offset of the opener.
    start: usize,
    /// Offset behind the opener markup.
    inner: usize,
    delim_base: usize,
    last_star: Option<usize>,
    last_slash: Option<usize>,
}

#[derive(Clone, Copy)]
struct DepthMark {
    mark: char,
    braced: bool,
    at: usize,
}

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

/// What a scan logs for the lint of comments in labels.
#[derive(Default)]
pub struct ScanLog {
    /// Whether it keeps only `unclosed` and `open`, which no other log keeps.
    pub atoms_only: bool,
    /// The open entries at line starts.
    pub stacks: Vec<OpenStack>,
    /// In source order, by comment and by label.
    pub cuts: Vec<CutLabel>,
    /// Each opener of an atom that found no closer in one of the passes, and one of a label.
    pub unclosed: Vec<usize>,
    /// The first note or image that stood open at the end of one of the passes.
    pub open: Option<usize>,
    has_open_label: bool,
    /// The last line comment so far.
    last_comment: Option<usize>,
}

/// The least distance of two logged stacks. A stack holds at most as many entries as the cap, so
/// the log stays linear.
const STACK_GAP: usize = 256;

/// At most this many notes that are text are opened again in a logged stack.
const MOST_TEXT_NOTES: usize = 8;
/// Opens a note again whose caret pairs are still ordinary.
const TEXT_NOTE_AROUND: &str = "^[a ";

/// The buffers of one scan, kept for the next content.
#[derive(Default)]
pub struct Bufs {
    brackets: Vec<Bracket>,
    open_delims: Vec<DepthMark>,
    /// Shared by the passes over one content.
    pub(super) memo: TextMemo,
    pub comments: Vec<(usize, usize)>,
    /// The log of the last pass; `None` keeps none.
    pub log: Option<ScanLog>,
}

impl Bufs {
    pub fn with_log() -> Self {
        Self {
            log: Some(ScanLog::default()),
            ..Self::default()
        }
    }

    /// Logs the openers that found no closer, and nothing else.
    pub fn with_atom_log() -> Self {
        Self {
            log: Some(ScanLog { atoms_only: true, ..ScanLog::default() }),
            ..Self::default()
        }
    }

    /// Whether a buffer holds more than `cap` entries.
    pub(super) fn exceeds(&self, cap: usize) -> bool {
        self.brackets.capacity() > cap
            || self.open_delims.capacity() > cap
            || self.memo.capacity() > cap
            || self.comments.capacity() > cap
    }
}

/// The result of the scan.
pub struct Scanned<'a> {
    pub toks: Vec<Tok<'a>>,
    /// Content ranges of braced comments, in order (C2-I-026).
    pub comments: Vec<(usize, usize)>,
}

struct Scanner<'r, 'e, 'a> {
    c: &'r Content<'e, 'a>,
    t: &'r str,
    b: &'r [u8],
    env: &'r Env<'e, 'a>,
    toks: Vec<Tok<'a>>,
    text_from: Option<usize>,
    brackets: Vec<Bracket>,
    open_delims: Vec<DepthMark>,
    last_star: Option<usize>,
    last_slash: Option<usize>,
    memo: &'r mut TextMemo,
    comments: Vec<(usize, usize)>,
    caption_done: bool,
    images: &'r AltImages,
    alts: AltRead,
    open_images: usize,
    notes_open: usize,
    notes: &'r mut Notes,
    /// What the open note reads, while one is open that may close: in it a caret pair opens nothing.
    reading: Option<BracketReading>,
    pass_notes: PassNotes,
    /// The last caret pair that opened.
    last_caret: Option<usize>,
    /// Text notes a closing bracket ended; each keeps its depth (C2-I-118).
    text_notes_gone: usize,
    /// Text notes on `brackets`.
    text_notes_open: usize,
    log: Option<ScanLog>,
    i: usize,
    /// Where the scan ends, and from where on it may end in front of that.
    end: usize,
    goal: usize,
    /// Whether it may end in an open note there.
    may_stop_short: bool,
    /// What stands behind this read, and what an earlier one found of it.
    recording: Option<RestReading>,
    rest: Option<&'r RestRecord>,
}

/// Bounds the passes that narrow the notes in which a caret pair opens nothing (C2-I-089).
pub(super) const MAX_PASSES: usize = 8;

/// What one pass read.
pub(super) struct Read<'a> {
    pub(super) out: Scanned<'a>,
    pub(super) alts: AltRead,
    pub(super) end: Mark,
    /// Whether the pass ended in an open note, so that only a later one tells where the part ends.
    pub(super) is_short: bool,
    pub(super) rest: Option<RestReading>,
}

/// Where a pass starts, and from where on it stops at the end of a part.
pub(super) struct Span<'m> {
    pub(super) from: &'m Mark,
    pub(super) goal: usize,
    /// Whether the first pass over the notes may stop in an open one.
    pub(super) may_stop_short: bool,
    /// This many bytes from the start on hold no form start: `step` would be false on each.
    pub(super) known: usize,
    /// Whether the read keeps what it finds of the brackets, and what an earlier one found.
    pub(super) records: bool,
    pub(super) rest: Option<&'m RestRecord>,
}

pub(super) fn scan_pass<'a>(
    c: &Content<'_, 'a>,
    env: &Env<'_, 'a>,
    toks: Vec<Tok<'a>>,
    bufs: &mut Bufs,
    span: &Span<'_>,
    images: &AltImages,
    notes: &mut Notes,
) -> (Read<'a>, PassNotes) {
    let mut log = bufs.log.take();
    if let Some(log) = &mut log {
        log.stacks.clear();
        log.cuts.clear();
        log.last_comment = None;
    }
    let mut comments = std::mem::take(&mut bufs.comments);
    comments.clear();
    let mut s = Scanner::new(c, env, toks, bufs, images, notes);
    s.comments = comments;
    s.log = log;
    s.goal = span.goal;
    s.may_stop_short = span.may_stop_short;
    s.recording = span.records.then(RestReading::default);
    s.rest = span.rest;
    s.start_at(span.from);
    if span.known > 0 && span.known <= s.b.len() {
        s.text_from = Some(0);
        s.i = span.known;
    }
    while s.advance() {}
    s.flush();
    let end = s.mark();
    let is_short = s.end < s.b.len() && s.notes_open > 0;
    if s.end == s.b.len() {
        s.log_open();
    }
    s.finish_brackets();
    if s.pass_notes.nested {
        s.nested_carets_to_text();
    }
    let Scanner {
        toks,
        comments,
        alts,
        pass_notes,
        brackets,
        open_delims,
        log,
        recording: rest,
        ..
    } = s;
    bufs.brackets = brackets;
    bufs.open_delims = open_delims;
    bufs.log = log;
    let out = Scanned { toks, comments };
    let read = Read {
        out,
        alts,
        end,
        is_short,
        rest,
    };
    (read, pass_notes)
}

/// The first bytes `Scanner::step` reads a form at.
static FORM_START: ByteSet = ByteSet::new(
    b"\\\n`!$\x7b%<@#:[^]*/",
    tables::BRACED_MARKS.as_bytes(),
    None,
);

/// Whether no form starts in `text` but line breaks.
pub(super) fn is_plain(text: &str) -> bool {
    text.bytes().all(|b| b == b'\n' || !FORM_START.has(b))
}

/// ASCII punctuation, which a backslash escapes.
static PUNCTUATION: ByteSet = ByteSet::new(b"!\"#$%&'()*+,-./", b":;<=>?@[\\]^_`{|}~", None);

/// The end of the line of the `%%` at `at` when only percent signs and bytes that start no form
/// follow it.
pub(super) fn comment_text_end(text: &str, at: usize) -> Option<usize> {
    let rest = text.as_bytes().get(at..).unwrap_or(&[]);
    let mut forms = rest.iter().enumerate().filter(|&(_, &b)| b != b'%' && FORM_START.has(b));
    match forms.next() {
        None => Some(text.len()),
        Some((n, b'\n')) => Some(at + n),
        Some(_) => None,
    }
}

impl<'r, 'e, 'a> Scanner<'r, 'e, 'a> {
    /// A scanner at the start of `c`, with the buffers of the last one.
    #[inline]
    fn new(
        c: &'r Content<'e, 'a>,
        env: &'r Env<'e, 'a>,
        mut toks: Vec<Tok<'a>>,
        bufs: &'r mut Bufs,
        images: &'r AltImages,
        notes: &'r mut Notes,
    ) -> Self {
        let t = c.text.as_str();
        toks.clear();
        let mut brackets = std::mem::take(&mut bufs.brackets);
        brackets.clear();
        let mut open_delims = std::mem::take(&mut bufs.open_delims);
        open_delims.clear();
        Self {
            c,
            t,
            b: t.as_bytes(),
            env,
            toks,
            text_from: None,
            brackets,
            open_delims,
            last_star: None,
            last_slash: None,
            memo: &mut bufs.memo,
            comments: Vec::new(),
            caption_done: env.kind != ContentKind::Caption,
            images,
            alts: AltRead::default(),
            open_images: 0,
            notes_open: 0,
            notes,
            reading: None,
            pass_notes: PassNotes::default(),
            last_caret: None,
            text_notes_gone: 0,
            text_notes_open: 0,
            log: None,
            i: 0,
            end: t.len(),
            goal: usize::MAX,
            may_stop_short: false,
            recording: None,
            rest: None,
        }
    }

    /// Reads the next form or text; false at the end.
    #[allow(clippy::inline_always)] // The reads ahead of a note call it too; out of line it costs every scan.
    #[inline(always)]
    fn advance(&mut self) -> bool {
        if self.i >= self.end {
            return false;
        }
        if !self.step() {
            self.text_char();
            self.skip_plain();
        }
        true
    }

    fn at(&self, i: usize) -> Option<u8> {
        self.b.get(i).copied()
    }

    fn char_at(&self, i: usize) -> Option<char> {
        self.t.get(i..).and_then(|s| s.chars().next())
    }

    /// The character before `i`, a braced comment skipped (C2-I-026).
    fn char_before(&self, i: usize) -> Option<char> {
        super::delim::char_before(self.t, &self.comments, i)
    }

    fn text_char(&mut self) {
        if self.text_from.is_none() {
            self.text_from = Some(self.i);
        }
        self.i += self.char_at(self.i).map_or(1, char::len_utf8);
    }

    /// Moves over bytes no form starts with: `step` is false on each of them.
    fn skip_plain(&mut self) {
        let rest = self.b.get(self.i..).unwrap_or(&[]);
        self.i += FORM_START.find(rest).unwrap_or(rest.len());
    }

    fn flush(&mut self) {
        if let Some(f) = self.text_from.take()
            && f < self.i
        {
            self.toks.push(Tok::new(
                f,
                self.i,
                K::Text {
                    val: None,
                    plain: true,
                },
            ));
        }
    }

    fn push(&mut self, v0: usize, v1: usize, k: K<'a>) -> usize {
        self.flush();
        self.toks.push(Tok::new(v0, v1, k));
        self.i = v1;
        self.toks.len() - 1
    }

    fn leaf(&mut self, v0: usize, v1: usize, node: Node<'a>, host: bool) -> usize {
        self.push(
            v0,
            v1,
            K::Leaf {
                node,
                host,
                transparent: false,
            },
        )
    }

    /// Tries every form at the current offset; false means plain text.
    fn step(&mut self) -> bool {
        let i = self.i;
        match self.b.get(i).copied().unwrap_or(0) {
            b'\\' => self.backslash(),
            b'\n' => self.line_break(),
            b'`' => self.code(i, i, CodeKind::Plain),
            b'!' => self.bang(),
            b'$' => self.dollar(),
            b'{' => self.brace(),
            b'%' => self.line_comment(),
            b'<' => self.angle(),
            c => self.step_marks(i, c),
        }
    }

    #[inline]
    fn step_marks(&mut self, i: usize, c: u8) -> bool {
        match c {
            b'@' | b'#' => self.sigil(),
            b':' => self.colon(),
            b'[' => self.open_bracket(),
            b'^' if self.at(i + 1) == Some(b'[') => self.note_open(i),
            b']' => self.close_bracket(),
            b'*' | b'/' => self.bare(),
            c if tables::BRACED_MARKS.as_bytes().contains(&c) => self.mark_run(c),
            _ => false,
        }
    }

    fn backslash(&mut self) -> bool {
        let i = self.i;
        match self.char_at(i + 1) {
            None => {
                self.push(i, i + 1, K::Break { hard: true });
            }
            Some('\n') => {
                self.push(i, i + 2, K::Break { hard: true });
            }
            Some(' ') => {
                if self.char_at(i + 2) == Some('\n') {
                    self.push(i, i + 3, K::Break { hard: true });
                } else if self.char_at(i + 2).is_none() {
                    self.push(i, i + 2, K::Break { hard: true });
                } else {
                    self.push(i, i + 2, K::Nbsp);
                }
            }
            Some(p) if p.is_ascii_punctuation() => self.escapes(i),
            Some(_) => return false,
        }
        true
    }

    /// The escapes from `i` on that touch are one text (C2-A-040): a long run costs one token.
    fn escapes(&mut self, i: usize) {
        let pairs = self.b.get(i..self.end).unwrap_or_default().chunks_exact(2);
        let is_escape = |pair: &[u8]| matches!(pair, [b'\\', mark] if PUNCTUATION.has(*mark));
        let count = pairs.take_while(|pair| is_escape(pair)).count();
        let end = i + 2 * count;
        let val = if count == 1 {
            self.c.slice(i + 1, end)
        } else {
            let marks = self.b.get(i..end).unwrap_or_default().iter().skip(1).step_by(2);
            let marks: Vec<u8> = marks.copied().collect();
            self.c.arena().str(std::str::from_utf8(&marks).unwrap_or_default())
        };
        self.push(i, end, K::Text { val: Some(val), plain: false });
    }

    fn line_break(&mut self) -> bool {
        let i = self.i;
        self.alts.lines.end(i, self.entries());
        let k = match self.c.join_at(i) {
            Some(Join::Cell) => K::CellJoin,
            _ => K::Break {
                hard: self.env.hard_breaks,
            },
        };
        self.push(i, i + 1, k);
        self.log_stack();
        if let Some(recording) = &mut self.recording {
            recording.line(i + 1);
        }
        self.end_part();
        true
    }

    fn code(&mut self, v0: usize, at: usize, kind: CodeKind) -> bool {
        let span = atoms::code_span(self.t.get(..self.memo.atom_limit(self.t, at)).unwrap_or(self.t), at);
        if !span.closed {
            self.log_unclosed(at);
            // C2-I-017: an unclosed run is text in every content.
            let run = self
                .b
                .get(at..)
                .map_or(0, |r| r.iter().take_while(|&&x| x == b'`').count());
            if self.text_from.is_none() {
                self.text_from = Some(v0);
            }
            self.i = at + run;
            return true;
        }
        let value = span.value;
        let end = span.end;
        let node = match kind {
            CodeKind::Plain => {
                if span.closed
                    && let Some((format, e)) = atoms::raw_marker(self.t, end)
                {
                    self.leaf(
                        v0,
                        e,
                        Node::RawInline(self.c.arena().alloc(RawInline {
                            format: self.c.keep(&format),
                            value: self.c.keep(value),
                            ..Default::default()
                        })),
                        false,
                    );
                    return true;
                }
                Node::Code(self.c.arena().alloc(Code {
                    value: self.c.keep(value),
                    ..Default::default()
                }))
            }
            CodeKind::Literal => Node::LiteralInline(self.c.arena().alloc(LiteralInline {
                value: self.c.keep(value),
                ..Default::default()
            })),
            CodeKind::Math(display) => Node::Math(self.c.arena().alloc(Math {
                value: self.c.keep(value),
                display,
                ..Default::default()
            })),
        };
        self.leaf(v0, end, node, true);
        true
    }

    fn bang(&mut self) -> bool {
        let i = self.i;
        match self.at(i + 1) {
            Some(b'`') => self.code(i, i + 1, CodeKind::Literal),
            Some(b'[') => {
                let bang = self.push(
                    i,
                    i + 1,
                    K::Text {
                        val: None,
                        plain: true,
                    },
                );
                self.push_bracket(i + 1, i + 2, BKind::Image { bang })
            }
            _ => false,
        }
    }

    fn dollar(&mut self) -> bool {
        let i = self.i;
        match (self.at(i + 1), self.at(i + 2)) {
            (Some(b'`'), _) => self.code(i, i + 1, CodeKind::Math(false)),
            (Some(b'$'), Some(b'`')) => self.code(i, i + 2, CodeKind::Math(true)),
            _ => false,
        }
    }

    fn attr_block(&mut self, i: usize) -> Option<(crate::attr::AttrBlock, usize)> {
        self.memo.attr_blocks.parse(self.t, i)
    }

    /// C2-I-043: the opening brace, first rule that matches.
    fn brace(&mut self) -> bool {
        let i = self.i;
        // C2-I-128: a snippet use is read before the four forms.
        if self.at(i + 1) == Some(b'{')
            && let Some((end, a, b)) = crate::snippet::use_at(self.t, i)
        {
            self.c.arena().note_snippet_use();
            let node = Node::SnippetUse(self.c.arena().alloc(crate::ast::SnippetUse {
                name: self.c.keep(self.t.get(a..b).unwrap_or("")),
                mode: crate::ast::SnippetUseMode::Inline,
                ..Default::default()
            }));
            self.leaf(i, end, node, false);
            return true;
        }
        if let Some((block, end)) = self.attr_block(i) {
            if block.empty {
                if self.empty_extension_host(i) {
                    self.push(i, end, K::Attr(Box::new(block)));
                    return true;
                }
                return false;
            }
            self.push(i, end, K::Attr(Box::new(block)));
            return true;
        }
        let mark = self.at(i + 1).unwrap_or(0);
        let after_mark = self.char_at(i + 2);
        if after_mark.is_some_and(is_joining) {
            return false;
        }
        match mark {
            b'%' if self.braced_comment() => true,
            b'#' if self.editorial() => true,
            m if tables::BRACED_MARKS.as_bytes().contains(&m) => {
                let tok = self.push(i, i + 2, K::Delim(Delim::BracedOpen(char::from(m))));
                if !self.depth_open(char::from(m), i)
                    && let Some(token) = self.toks.get_mut(tok)
                {
                    token.make_text(true);
                }
                true
            }
            _ => false,
        }
    }

    /// C2-I-040: an empty block advances the host span so later glued blocks still attach.
    fn empty_extension_host(&self, mut at: usize) -> bool {
        for tok in self.toks.iter().rev() {
            if tok.v1 != at {
                return false;
            }
            match &tok.k {
                K::Attr(_) => at = tok.v0,
                K::Close { open, .. } => {
                    return matches!(
                        self.toks.get(*open).map(|t| &t.k),
                        Some(K::Open {
                            kind: Kind::Extension(_),
                            ..
                        })
                    );
                }
                _ => return false,
            }
        }
        false
    }

    /// The `%}` that closes the braced comment at `i`.
    fn comment_closer(&mut self, i: usize) -> Option<usize> {
        let limit = self.memo.atom_limit(self.t, i);
        self.memo.percent_closers.find(self.t, i + 2..limit)
    }

    /// The offset behind the braced comments that start at `i` (C2-I-026);
    /// a comment to the right has not entered `comments` yet.
    fn past_comments(&mut self, mut i: usize) -> usize {
        while self.t.get(i..).is_some_and(|s| s.starts_with("{%"))
            && !self.char_at(i + 2).is_some_and(is_joining)
            && let Some(k) = self.comment_closer(i)
        {
            i = k + 2;
        }
        i
    }

    fn braced_comment(&mut self) -> bool {
        let i = self.i;
        let Some(k) = self.comment_closer(i) else {
            self.log_unclosed(i);
            return false;
        };
        let raw = self.t.get(i + 2..k).unwrap_or("");
        let raw = raw.strip_prefix(' ').unwrap_or(raw);
        let raw = raw.strip_suffix(' ').unwrap_or(raw);
        let node = Node::Comment(self.c.arena().alloc(Comment {
            form: CommentForm::Braced,
            value: self.c.keep(raw),
            ..Default::default()
        }));
        self.push(
            i,
            k + 2,
            K::Leaf {
                node,
                host: false,
                transparent: true,
            },
        );
        self.comments.push((i, k + 2));
        true
    }

    fn editorial(&mut self) -> bool {
        let i = self.i;
        let limit = self.memo.atom_limit(self.t, i);
        let Some(k) = self.memo.hash_closers.find(self.t, i + 2..limit) else {
            self.log_unclosed(i);
            return false;
        };
        if k == i + 2 {
            return false;
        }
        let value = self.c.slice(i + 2, k);
        self.leaf(
            i,
            k + 2,
            Node::CriticComment(self.c.arena().alloc(CriticComment {
                value,
                ..Default::default()
            })),
            true,
        );
        true
    }

    /// C2-I-023, C2-I-024: a line comment takes the spaces before it and the
    /// rest of its line, every closer on it included; `%%` directly after an
    /// opener is text. An image alt is source, so `%%` in it is text (C2-I-074).
    fn line_comment(&mut self) -> bool {
        let i = self.i;
        if self.env.kind == ContentKind::LineBlockLine
            || !atoms::comment_start(self.t, i)
            || self.in_image_alt(i)
        {
            return false;
        }
        let end = self
            .t
            .get(i..)
            .and_then(|s| s.find('\n'))
            .map_or(self.t.len(), |e| e + i);
        let mut start = i;
        if let Some(f) = self.text_from {
            while start > f && matches!(self.at(start - 1), Some(b' ' | b'\t')) {
                start -= 1;
            }
        }
        let raw = self.t.get(i + 2..end).unwrap_or("");
        let raw = raw
            .strip_prefix(' ')
            .unwrap_or(raw)
            .trim_end_matches([' ', '\t']);
        let node = Node::Comment(self.c.arena().alloc(Comment {
            form: CommentForm::Line,
            value: self.c.keep(raw),
            ..Default::default()
        }));
        if let Some(log) = &mut self.log {
            log.last_comment = Some(i);
        }
        self.i = start;
        self.leaf(start, end, node, false);
        true
    }

    /// C2-I-024, C2-I-074: whether an open image keeps the `%%` at `at` as alt source.
    fn in_image_alt(&mut self, at: usize) -> bool {
        let keeps = self.keeps_percent(at);
        if keeps {
            self.alts.keep(at, false);
            self.alts.lines.keep(self.entries());
        }
        keeps
    }

    fn keeps_percent(&mut self, at: usize) -> bool {
        self.alts.met_percent = true;
        let in_image = self.open_images > 0;
        let keeps = self.images.keeps(at, in_image, &self.alts, self.t);
        if !keeps && self.images.is_new_comment(at, &self.alts) {
            self.pass_comment(at);
        }
        keeps
    }

    /// The `%%` at `at` is a comment as this pass reads it.
    fn pass_comment(&mut self, at: usize) {
        self.alts.passed.push(at);
        if let Some(recording) = &mut self.recording {
            recording.vary(at);
        }
        if !self.alts.lines.is_empty() && self.hides_brackets(at) {
            // An image that is open once a line above is settled may keep it.
            self.alts.lines.forget();
        }
    }

    /// Whether the line behind `at` holds a closer, or may open an atom or a note label that runs
    /// over later ones.
    fn hides_brackets(&self, at: usize) -> bool {
        let rest = self.t.get(at..).unwrap_or_default();
        let line = rest.lines().next().unwrap_or_default();
        line.contains([']', '`', '{', '<']) || line.contains("[^")
    }

    fn entries(&self) -> Depth {
        Depth {
            brackets: self.brackets.len(),
            all: self.depth(),
        }
    }

    fn angle(&mut self) -> bool {
        let i = self.i;
        // An unclosed cross-reference is no autolink either.
        if !self.memo.closes_xref(self.t, i) {
            return false;
        }
        match atoms::angle(self.t, i) {
            Some(Angle::Xref { key, end }) => {
                let node = Node::Xref(self.c.arena().alloc(Xref {
                    key: self.c.keep(&key),
                    namespace: XrefNamespace::Heading,
                    ..Default::default()
                }));
                self.leaf(i, end, node, false);
                true
            }
            Some(Angle::Autolink { href, body, end }) => {
                // GAP INL-001: `text` only where the visible text differs from `href`.
                let text = (body != href).then(|| self.c.keep(&body));
                self.leaf(
                    i,
                    end,
                    Node::Autolink(self.c.arena().alloc(Autolink {
                        href: self.c.keep(&href),
                        text,
                        ..Default::default()
                    })),
                    true,
                );
                true
            }
            None => false,
        }
    }

    /// C2-I-090: a sigil starts a form at the start or after a non-letter-or-number.
    fn boundary(&self, i: usize) -> bool {
        self.char_before(i).is_none_or(|c| !is_word(c))
    }

    fn sigil(&mut self) -> bool {
        let i = self.i;
        let at = self.at(i) == Some(b'@');
        if !at && !self.caption_done && self.caption_mark(i) {
            return true;
        }
        if !self.boundary(i) {
            return false;
        }
        let Some(end) = atoms::sigil_name(self.t, i + 1) else {
            return false;
        };
        let name = self.c.slice(i + 1, end);
        let node = if at {
            Node::Mention(self.c.arena().alloc(Mention {
                target: name,
                kind: "user",
                ..Default::default()
            }))
        } else {
            Node::Tag(self.c.arena().alloc(Tag {
                name,
                ..Default::default()
            }))
        };
        self.leaf(i, end, node, false);
        true
    }

    /// C2-B-207: a bare `#` in a caption is a mark candidate; the delimiter
    /// pass keeps the first one outside markup.
    fn caption_mark(&mut self, i: usize) -> bool {
        let bare = self
            .at(i + 1)
            .is_none_or(|c| !(c.is_ascii_alphanumeric() || c == b'_' || c == b'-'));
        if bare {
            self.push(i, i + 1, K::CaptionMark);
        }
        bare
    }

    fn colon(&mut self) -> bool {
        let i = self.i;
        if !self.boundary(i) {
            return false;
        }
        if let Some(end) = atoms::symbol(self.t, i) {
            let name = self.c.slice(i + 1, end);
            self.leaf(
                i,
                end + 1,
                Node::Symbol(self.c.arena().alloc(Symbol {
                    name,
                    ..Default::default()
                })),
                true,
            );
            return true;
        }
        if (self.char_before(i) != Some(':') || self.escaped_colon_before(i))
            && let Some(br) = atoms::extension(self.t, i)
        {
            return self.push_bracket(i, br + 1, BKind::Ext);
        }
        false
    }

    /// C2-I-129: a braced comment erases its bytes, leaving an escaped colon as the preceding token.
    fn escaped_colon_before(&self, mut i: usize) -> bool {
        let mut at = self.toks.len();
        while let Some(tok) = at.checked_sub(1).and_then(|p| self.toks.get(p)) {
            if tok.v1 != i {
                break;
            }
            if matches!(
                tok.k,
                K::Leaf {
                    transparent: true,
                    ..
                }
            ) {
                i = tok.v0;
                at -= 1;
                continue;
            }
            return self.b.get(i.wrapping_sub(1)) == Some(&b':')
                && matches!(tok.k, K::Text { plain: false, .. })
                && self.b.get(tok.v0) == Some(&b'\\');
        }
        false
    }

    fn open_bracket(&mut self) -> bool {
        let i = self.i;
        if self.at(i + 1) == Some(b'^') && !self.carets_ordinary(i) {
            self.open_caret(i);
            return self.footnote_ref(i);
        }
        self.push_bracket(i, i + 1, BKind::Plain)
    }

    /// C2-I-087: `[^label]`; with no label the `[` is text.
    fn footnote_ref(&mut self, i: usize) -> bool {
        let label = self.label(i + 2);
        self.log_cut(&label, i + 2, false);
        if let Label::Ok(e, end) = label {
            // C2-B-224 lists no footnote label: `\|` stays in its key.
            let key = fold_label(self.t.get(i + 2..e).unwrap_or(""));
            if !key.is_empty() {
                let node = Node::FootnoteRef(self.c.arena().alloc(FootnoteRef {
                    key: self.c.keep(&key),
                    namespace: "footnote",
                    ..Default::default()
                }));
                self.leaf(i, end, node, true);
                return true;
            }
        }
        self.text_char();
        true
    }

    /// The label from `at`, over a `%%` in it that is alt text.
    fn label(&mut self, at: usize) -> Label {
        let label = self.memo.label(self.t, at, self.comments_on());
        let Label::Unclosed(comment) = label else {
            return label;
        };
        if !self.keeps_percent(comment) {
            if self.images.is_new_comment(comment, &self.alts) {
                // The label may end on a later line.
                self.alts.lines.forget();
            }
            self.alts.cut_label(comment);
            return label;
        }
        let label = self.memo.label(self.t, at, false);
        if matches!(label, Label::Ok(..)) {
            self.alts.keep(comment, true);
            self.alts.lines.keep(Depth::default());
        }
        label
    }

    fn log_unclosed(&mut self, opener: usize) {
        if let Some(log) = self.log.as_mut().filter(|log| log.atoms_only) {
            log.unclosed.push(opener);
        }
    }

    fn log_open(&mut self) {
        let Some(log) = self.log.as_mut().filter(|log| log.atoms_only) else {
            return;
        };
        let mut open = self.brackets.iter();
        let first = open.find(|entry| matches!(entry.kind, BKind::Footnote { .. } | BKind::Image { .. }));
        if let Some(entry) = first {
            log.open = Some(log.open.map_or(entry.start, |start| start.min(entry.start)));
        }
    }

    fn log_cut(&mut self, label: &Label, inner: usize, of_image: bool) {
        let Some(log) = &mut self.log else {
            return;
        };
        match *label {
            Label::Unclosed(comment) if !log.atoms_only => log.cuts.push(CutLabel {
                comment,
                inner,
                of_image,
            }),
            // Where one finds no `]`, none behind it does.
            Label::End if log.atoms_only && !log.has_open_label => {
                log.has_open_label = true;
                log.unclosed.push(inner - 1);
            }
            _ => {}
        }
    }

    fn comments_on(&self) -> bool {
        self.env.kind != ContentKind::LineBlockLine
    }

    /// C2-I-079 with C2-B-224: the folded key of a label source.
    fn label_key(&self, a: usize, b: usize) -> String {
        let raw = self.t.get(a..b).unwrap_or("");
        if self.env.kind == ContentKind::Cell {
            fold_label(&raw.replace("\\|", "|"))
        } else {
            fold_label(raw)
        }
    }

    /// C2-I-118: a capped opener is text and takes no closer.
    fn push_bracket(&mut self, v0: usize, v1: usize, kind: BKind) -> bool {
        let open = self.depth();
        self.alts.peak = self.alts.peak.max(open);
        let delim_base = self.open_delims.len();
        if let Some(reading) = &mut self.reading {
            // An image opener is read at its `!`.
            let at = v0 - usize::from(matches!(kind, BKind::Image { .. }));
            reading.open(at, self.brackets.len());
        }
        if let Some(recording) = &mut self.recording {
            recording.open();
        }
        // A settled note keeps the depth entry it took when it was pushed.
        if open >= self.env.depth_cap && kind != BKind::TextNote {
            self.alts.capped.get_or_insert(v0);
            if kind == BKind::Ext && let Some(reading) = &mut self.reading {
                reading.refuse_extension();
            }
            if matches!(kind, BKind::Ext | BKind::Footnote { .. })
                && let Some(recording) = &mut self.recording
            {
                // The closer it lacks takes a tail here.
                recording.vary(self.b.len());
            }
            self.flush();
            self.text_from = Some(v0);
            self.i = v1;
            return true;
        }
        let tok = self.push(v0, v1, K::Pending);
        match kind {
            BKind::Image { .. } => self.open_images += 1,
            BKind::Footnote { .. } => self.start_note(v0),
            BKind::TextNote => self.text_notes_open += 1,
            BKind::Ext => {
                if let Some(reading) = &mut self.reading {
                    reading.open_extension(self.brackets.len());
                }
            }
            BKind::Plain => {}
        }
        self.brackets.push(Bracket {
            tok,
            kind,
            start: v0,
            inner: v1,
            delim_base,
            last_star: self.last_star.take(),
            last_slash: self.last_slash.take(),
        });
        true
    }

    fn close_bracket(&mut self) -> bool {
        // A `]` that closes no bracket leaves the text notes and their
        // bounds on the stack, as in carve-js.
        if self.brackets.len() == self.text_notes_open {
            self.record_closer(None);
            self.alts.lines.close(None);
            return false;
        }
        self.end_text_notes();
        let Some(top) = self.brackets.pop() else {
            return false;
        };
        self.record_closer(Some(top.kind));
        self.alts.lines.close(Some(self.brackets.len()));
        let i = self.i;
        if let Some(reading) = &mut self.reading {
            reading.close(i, self.brackets.len());
        }
        if matches!(top.kind, BKind::Image { .. }) {
            self.open_images -= 1;
        }
        let consumed = match top.kind {
            BKind::Footnote { number } => {
                if self.alts.kept_behind(top.start) {
                    self.alts.lines.close_note();
                }
                self.end_note(number, i + 1);
                self.form(&top, i, i + 1, Kind::InlineFootnote, None);
                true
            }
            BKind::Ext => {
                let name = self.t.get(top.start + 1..top.inner - 1).unwrap_or("").to_string();
                self.form(&top, i, i + 1, Kind::Extension(name), None);
                true
            }
            BKind::Plain | BKind::Image { .. } | BKind::TextNote => {
                self.alts.closing =
                    matches!(top.kind, BKind::Image { .. }) && self.alts.kept_behind(top.inner);
                self.close_pair(&top, i);
                self.alts.closing = false;
                self.record_tail(i);
                true
            }
        };
        if self
            .toks
            .get(top.tok)
            .is_some_and(|t| matches!(t.k, K::Open { .. }))
        {
            self.open_delims.truncate(top.delim_base);
            self.last_star = top.last_star;
            self.last_slash = top.last_slash;
        } else {
            self.last_star = self.last_star.or(top.last_star);
            self.last_slash = self.last_slash.or(top.last_slash);
        }
        consumed
    }

    fn form(
        &mut self,
        top: &Bracket,
        v0: usize,
        v1: usize,
        kind: Kind,
        attrs: Option<crate::attr::AttrBlock>,
    ) {
        let close = self.push(
            v0,
            v1,
            K::Close {
                open: top.tok,
                attrs: attrs.map(Box::new),
            },
        );
        if let Some(t) = self.toks.get_mut(top.tok) {
            t.k = K::Open {
                kind,
                sort: Sort::Bracket,
                close,
            };
        }
    }

    /// A `]` passes the text notes on top of the stack: they stay text and
    /// end, and it closes the bracket below them.
    fn end_text_notes(&mut self) {
        while self
            .brackets
            .last()
            .is_some_and(|b| b.kind == BKind::TextNote)
        {
            let Some(note) = self.brackets.pop() else {
                break;
            };
            if let Some(t) = self.toks.get_mut(note.tok) {
                t.make_text(true);
            }
            self.last_star = self.last_star.or(note.last_star);
            self.last_slash = self.last_slash.or(note.last_slash);
            self.text_notes_gone += 1;
            self.text_notes_open -= 1;
        }
    }

    fn fail_pair(&mut self, top: &Bracket) {
        if let Some(t) = self.toks.get_mut(top.tok) {
            t.make_text(true);
        }
        self.text_char();
    }

    /// C2-I-006: what is glued to the closing bracket decides the construct.
    fn close_pair(&mut self, top: &Bracket, i: usize) {
        match self.at(i + 1) {
            Some(b'(') => match self.link_tail(i + 1) {
                Some(tail) => {
                    let target = Target::Direct {
                        href: tail.dest,
                        tooltip: tail.title,
                    };
                    self.link(top, i, tail.end, target);
                }
                None => self.fail_pair(top),
            },
            Some(b'[') => self.reference(top, i),
            Some(b'{') if self.span(top, i) => {}
            _ => {
                if !self.shortcut(top, i) {
                    self.fail_pair(top);
                }
            }
        }
    }

    fn link_tail(&mut self, i: usize) -> Option<atoms::Tail> {
        let cell = self.env.kind == ContentKind::Cell;
        atoms::link_tail(self.t, i, cell, &mut self.memo.unclosed_parens)
    }

    fn reference(&mut self, top: &Bracket, i: usize) {
        if self.at(i + 2) == Some(b']') {
            let key = self.label_key(top.inner, i);
            if key.is_empty() {
                self.fail_pair(top);
            } else {
                self.link(
                    top,
                    i,
                    i + 3,
                    Target::Ref {
                        key,
                        form: LinkRefForm::Collapsed,
                    },
                );
            }
            return;
        }
        // C2-I-078: a label starting with an at-sign or a caret is none.
        if matches!(self.at(i + 2), Some(b'@' | b'^')) {
            self.fail_pair(top);
            return;
        }
        let label = self.label(i + 2);
        self.log_cut(&label, i + 2, matches!(top.kind, BKind::Image { .. }));
        if let Label::Ok(e, end) = label {
            let key = self.label_key(i + 2, e);
            if !key.is_empty() {
                self.link(
                    top,
                    i,
                    end,
                    Target::Ref {
                        key,
                        form: LinkRefForm::Full,
                    },
                );
                return;
            }
        }
        // GAP INL-004: an unclosed or empty label still lets the pair be a shortcut.
        if !self.shortcut(top, i) {
            self.fail_pair(top);
        }
    }

    /// C2-I-064: a bracket pair with a glued attribute run is a span.
    fn span(&mut self, top: &Bracket, i: usize) -> bool {
        let Some((mut block, mut end)) = self.attr_block(i + 1) else {
            return false;
        };
        let first_end = end;
        while let Some((next, e)) = self.attr_block(end) {
            block.append(next);
            end = e;
        }
        if end != first_end {
            block.attrs.fold_keys();
        }
        self.form(top, i, end, Kind::Span, Some(block));
        true
    }

    /// C2-I-072, C2-I-101: a pair whose folded text is a defined key.
    fn shortcut(&mut self, top: &Bracket, i: usize) -> bool {
        // Without a definition no label resolves; folding every one made nested brackets quadratic.
        if self.env.link_keys.is_empty() {
            return false;
        }
        let raw = self.t.get(top.inner..i).unwrap_or("");
        if raw.starts_with('@') {
            return false;
        }
        let key = self.label_key(top.inner, i);
        if key.is_empty() || !self.env.link_keys.contains(&key) {
            return false;
        }
        self.link(
            top,
            i,
            i + 1,
            Target::Ref {
                key,
                form: LinkRefForm::Shortcut,
            },
        );
        true
    }

    fn link(&mut self, top: &Bracket, i: usize, end: usize, target: Target) {
        if let BKind::Image { bang } = top.kind {
            self.image(top, bang, i, end, target);
            return;
        }
        let kind = match target {
            Target::Direct { href, tooltip } => Kind::Link(Box::new(LinkTarget {
                href: Some(href),
                tooltip,
                key: None,
                form: None,
            })),
            Target::Ref { key, form } => Kind::Link(Box::new(LinkTarget {
                href: None,
                tooltip: None,
                key: Some(key),
                form: Some(form),
            })),
        };
        self.form(top, i, end, kind, None);
    }

    /// An image is one leaf; its alt is the source of the bracket content.
    fn image(&mut self, top: &Bracket, bang: usize, i: usize, end: usize, target: Target) {
        self.flush();
        self.alts.form(top.inner..i);
        let alt = self.t.get(top.inner..i).unwrap_or("");
        let alt = if alt.contains('\\') {
            self.c.arena().str(&unescape_alt(alt))
        } else {
            self.c.keep(alt)
        };
        let mut img = Image {
            alt: Some(alt),
            ..Default::default()
        };
        match target {
            Target::Direct { href, tooltip } => {
                img.src = Some(self.c.keep(&href));
                img.tooltip = tooltip.map(|t| self.c.keep(&t));
            }
            Target::Ref { key, form } => {
                img.key = Some(self.c.keep(&key));
                img.namespace = Some("link");
                img.ref_form = Some(match form {
                    LinkRefForm::Full => ImageRefForm::Full,
                    LinkRefForm::Collapsed => ImageRefForm::Collapsed,
                    LinkRefForm::Shortcut => ImageRefForm::Shortcut,
                });
            }
        }
        let v0 = self.toks.get(bang).map_or(i, |t| t.v0);
        for t in self.toks.iter_mut().skip(bang) {
            t.k = K::Skip;
        }
        if let Some(t) = self.toks.get_mut(bang) {
            *t = Tok::new(
                v0,
                end,
                K::Leaf {
                    node: Node::Image(self.c.arena().alloc(img)),
                    host: true,
                    transparent: false,
                },
            );
        }
        self.i = end;
    }

    fn finish_brackets(&mut self) {
        self.pass_notes.reading = self.reading.take();
        for top in self.brackets.drain(..) {
            if let Some(t) = self.toks.get_mut(top.tok) {
                t.make_text(true);
            }
        }
    }

    /// A bare `*` or `/` (C2-I-046, C2-I-049, C2-I-050).
    fn bare(&mut self) -> bool {
        let i = self.i;
        let c = self.at(i).unwrap_or(0);
        let n = self
            .b
            .get(i..)
            .map_or(0, |s| s.iter().take_while(|&&x| x == c).count());
        if self.at(i + n) == Some(b'}') {
            return self.mark_run(c);
        }
        if n >= 2 {
            for _ in 0..n {
                self.text_char();
            }
            return true;
        }
        let next = self.past_comments(i + 1);
        if self.char_at(next).is_some_and(is_joining) {
            return false;
        }
        let mark = char::from(c);
        let read = self.depth_bare(i, next, mark);
        let tok = self.push(
            i,
            i + 1,
            K::Delim(Delim::Bare {
                mark,
                may_open: read == BareRead::Delim,
            }),
        );
        if read == BareRead::Text
            && let Some(token) = self.toks.get_mut(tok)
        {
            token.make_text(true);
        }
        true
    }

    /// C2-I-057: a run of marks before `}`; only the last is the closer.
    fn mark_run(&mut self, c: u8) -> bool {
        let i = self.i;
        let n = self
            .b
            .get(i..)
            .map_or(0, |s| s.iter().take_while(|&&x| x == c).count());
        if self.at(i + n) != Some(b'}') {
            // Linear: the run is text but its last mark is read again (`^[`).
            for _ in 1..n {
                self.text_char();
            }
            return n > 1;
        }
        for _ in 1..n {
            self.text_char();
        }
        let at = i + n - 1;
        let mark = char::from(c);
        let closed = self.depth_close(mark, true, at);
        let read = if !closed && n == 1 && matches!(c, b'*' | b'/') {
            self.depth_bare(at, at + 1, mark)
        } else {
            BareRead::Delim
        };
        let capped = read == BareRead::Text;
        let tok = self.push(
            at,
            at + 2,
            K::Delim(Delim::BracedClose {
                mark,
                alone: n == 1,
                may_open: read == BareRead::Delim,
            }),
        );
        // The slot the `}` takes when the mark falls back to the bare rules.
        self.toks.push(Tok::new(at + 1, at + 2, K::Skip));
        if capped {
            if let Some(token) = self.toks.get_mut(tok) {
                token.v1 = at + 1;
                token.make_text(true);
            }
            if let Some(brace) = self.toks.last_mut() {
                brace.make_text(true);
            }
        }
        true
    }

    fn depth_base(&self) -> usize {
        self.brackets.last().map_or(0, |b| b.delim_base)
    }

    /// C2-I-118: the entries open on the bracket and the delimiter stack.
    fn depth(&self) -> usize {
        self.brackets.len() + self.open_delims.len() + self.text_notes_gone
    }

    /// Opens a delimiter where there is room for it.
    fn push_delim(&mut self, delim: DepthMark) -> bool {
        let open = self.depth();
        self.alts.peak = self.alts.peak.max(open);
        let has_room = open < self.env.depth_cap;
        if has_room {
            self.open_delims.push(delim);
        }
        if let Some(recording) = &mut self.recording {
            recording.delimiter(self.open_delims.len(), has_room);
        }
        if let Some(reading) = &mut self.reading {
            if has_room {
                reading.delimiter(self.open_delims.len());
            } else {
                reading.refuse_delimiter();
            }
        }
        has_room
    }

    fn log_stack(&mut self) {
        let Some(log) = &self.log else {
            return;
        };
        if log.atoms_only || log.stacks.last().is_some_and(|last| self.i < last.at + STACK_GAP) {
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

    /// The opener of a caret pair that is an ordinary bracket. A pass in which such pairs open reads a
    /// label there, which a comment behind it cuts. Behind the span of its note it stays a bracket.
    fn caret_opener(&self, start: usize, in_note: bool) -> &'static str {
        if !in_note {
            return "[a ";
        }
        let comment = self.log.as_ref().and_then(|log| log.last_comment);
        if comment > Some(start) { "[^a %%\na " } else { "[^a " }
    }

    /// The notes in front that are text because of a caret pair in them, which take no entry here. In a
    /// second read one may close, so each is opened again where there is room for it. Where it closed in
    /// front of this place while its caret pairs opened, the text does so too, and leaves it open as soon
    /// as they are brackets.
    fn text_note_openers(&self) -> Vec<(usize, &'static str)> {
        let room = self.env.depth_cap.saturating_sub(self.depth() + 3).min(MOST_TEXT_NOTES);
        let notes = self.notes.closed_texts(self.i, room).into_iter();
        notes.map(|(start, end)| (start, if end > self.i { TEXT_NOTE_AROUND } else { "^[[^a[b]]a " })).collect()
    }

    /// Text that opens the open entries again, in their order. No closer takes the braced mark that
    /// stands for a text note which is gone.
    fn openers(&self) -> String {
        let mut out = "{=a ".repeat(self.text_notes_gone);
        let mut from = 0;
        let texts = self.text_note_openers();
        let texts_around = texts.iter().find(|note| note.1 == TEXT_NOTE_AROUND).map(|note| note.0);
        let mut texts = texts.into_iter().peekable();
        for bracket in &self.brackets {
            while let Some((_, opener)) = texts.next_if(|note| note.0 < bracket.start) {
                out.push_str(opener);
            }
            let words = [("x*y ", bracket.last_star), ("x/y ", bracket.last_slash)];
            self.reopen_marks(from..bracket.delim_base, words, &mut out);
            from = bracket.delim_base;
            out.push_str(match bracket.kind {
                BKind::Plain if self.at(bracket.inner) == Some(b'^') => {
                    let in_note = texts_around.is_some_and(|start| start < bracket.start);
                    self.caret_opener(bracket.start, in_note)
                }
                BKind::Plain => "[a ",
                BKind::Image { .. } => "![a ",
                BKind::Footnote { .. } | BKind::TextNote => "^[a ",
                BKind::Ext => ":x[a ",
            });
        }
        out.extend(texts.map(|(_, opener)| opener));
        let words = [("x*y ", self.last_star), ("x/y ", self.last_slash)];
        self.reopen_marks(from..self.open_delims.len(), words, &mut out);
        out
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

    fn depth_open(&mut self, mark: char, at: usize) -> bool {
        self.push_delim(DepthMark {
            mark,
            braced: true,
            at,
        })
    }

    fn depth_close(&mut self, mark: char, braced: bool, at: usize) -> bool {
        let base = self.depth_base();
        if let Some(j) = self.open_delims.get(base..).and_then(|marks| {
            marks
                .iter()
                .rposition(|m| m.mark == mark && m.braced == braced)
        }) {
            if self
                .open_delims
                .get(base + j)
                .is_some_and(|opener| opener.at + 2 == at)
            {
                self.open_delims.remove(base + j);
            } else {
                self.open_delims.truncate(base + j);
            }
            true
        } else {
            false
        }
    }

    /// `next` is the offset behind the mark and the braced comments after it.
    fn depth_bare(&mut self, at: usize, next: usize, mark: char) -> BareRead {
        let before = self.char_before(at);
        let after = self.depth_after(next);
        if before.is_some_and(is_word) && after.is_some_and(is_word) {
            if mark == '*' {
                self.last_star = Some(at);
            } else {
                self.last_slash = Some(at);
            }
            return BareRead::Delim;
        }
        let can_close = !is_flank_space(before.unwrap_or(' ')) && after.is_none_or(|a| !is_word(a));
        let can_open = before.is_none_or(|b| !is_word(b)) && !is_flank_space(after.unwrap_or(' '));
        let base = self.depth_base();
        let pair = self
            .open_delims
            .get(base..)
            .and_then(|marks| marks.iter().rposition(|m| m.mark == mark && !m.braced));
        if can_close && let Some(j) = pair {
            self.close_depth_bare(base, j, at, mark);
            BareRead::Delim
        } else if can_open
            && self.push_delim(DepthMark {
                mark,
                braced: false,
                at,
            })
        {
            BareRead::Delim
        } else if can_open && can_close {
            // C2-I-118: at the cap only the closer side is left. The delimiter
            // pass may still pair it once pending brackets settle as text.
            BareRead::Closer
        } else if can_open {
            BareRead::Text
        } else {
            BareRead::Delim
        }
    }

    fn close_depth_bare(&mut self, base: usize, j: usize, at: usize, mark: char) {
        let opener = self.open_delims.get(base + j).map_or(at, |entry| entry.at);
        let between = if mark == '*' {
            self.last_star
        } else {
            self.last_slash
        };
        if between.is_some_and(|pos| pos > opener) {
            self.open_delims.remove(base + j);
        } else {
            self.open_delims.truncate(base + j);
        }
    }

    fn depth_after(&self, i: usize) -> Option<char> {
        super::delim::Ctx {
            t: self.t,
            comments: &self.comments,
            cap: self.env.depth_cap,
        }
        .after(i)
    }
}

/// C2-I-074: alt text keeps source spelling except escapes of ASCII punctuation.
fn unescape_alt(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut chars = source.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\' && chars.peek().is_some_and(char::is_ascii_punctuation) {
            out.push(chars.next().unwrap_or('\\'));
        } else {
            out.push(ch);
        }
    }
    out
}

/// How the depth shadow reads a bare mark (C2-I-118).
#[derive(Clone, Copy, PartialEq, Eq)]
enum BareRead {
    Delim,
    /// Read at the cap behind pending plain brackets: it may only close.
    Closer,
    Text,
}

#[derive(Clone, Copy)]
enum CodeKind {
    Plain,
    Literal,
    Math(bool),
}

enum Target {
    Direct {
        href: String,
        tooltip: Option<String>,
    },
    Ref {
        key: String,
        form: LinkRefForm,
    },
}

/// C2-I-047, C2-I-048 helper shared with the delimiter pass.
#[must_use]
pub fn is_space(c: Option<char>) -> bool {
    c.is_none_or(is_flank_space)
}
