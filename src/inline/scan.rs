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
use super::note_passes::{Notes, OwnReads, PassNotes};
use super::alt_images::{AltImages, AltRead, Kept, Opener};
use super::closed_lines::Depth;
use std::ops::Range;

pub(super) mod probe;

#[derive(Debug, Clone, PartialEq, Eq)]
enum BKind {
    Plain,
    /// `![`; `bang` is the token of the `!`.
    Image {
        bang: usize,
    },
    Footnote,
    /// C2-I-089: a settled `^[` that never closes, read as text. It keeps
    /// its depth and delimiter floor (C2-I-118) but no `]` closes it.
    TextNote,
    Ext(String),
}

struct Bracket {
    tok: usize,
    kind: BKind,
    /// Offset of the opener.
    start: usize,
    /// The caret pairs read before this opener, to see one inside it.
    carets: usize,
    /// C2-I-089: a note of `Notes::demote`, in which a caret pair opens nothing.
    demotes: bool,
    /// C2-I-089: the `[` of a `Notes::demote` note read inside a demoting note.
    /// It closes where that note would, so it settles the note in this pass.
    probes: Option<usize>,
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

/// The least distance of two logged stacks. A stack holds at most as many entries as the cap, so
/// the log stays linear.
const STACK_GAP: usize = 256;

/// The stacks of one scan, kept for the next content.
#[derive(Default)]
pub struct Bufs {
    brackets: Vec<Bracket>,
    open_delims: Vec<DepthMark>,
    barriers: Vec<usize>,
    pub comments: Vec<(usize, usize)>,
    /// The open entries at line starts in the last pass; `None` keeps no log.
    pub stacks: Option<Vec<OpenStack>>,
}

impl Bufs {
    pub fn with_stacks() -> Self {
        Self {
            stacks: Some(Vec::new()),
            ..Self::default()
        }
    }

    /// Whether a buffer holds more than `cap` entries.
    pub(super) fn exceeds(&self, cap: usize) -> bool {
        self.brackets.capacity() > cap
            || self.open_delims.capacity() > cap
            || self.barriers.capacity() > cap
            || self.comments.capacity() > cap
    }
}

/// Finds the closer of a braced atom. What a failed search passed is not searched again, so the
/// searches stay linear.
struct CloserSearch {
    closer: &'static str,
    /// The last closer of the text, searched when the first opener asks.
    last: Option<Option<usize>>,
    without: Range<usize>,
}

impl CloserSearch {
    const fn new(closer: &'static str) -> Self {
        Self {
            closer,
            last: None,
            without: 0..0,
        }
    }

    fn find(&mut self, text: &str, range: Range<usize>) -> Option<usize> {
        let last = *self.last.get_or_insert_with(|| text.rfind(self.closer));
        if last? < range.start
            || self.without.contains(&range.start) && range.end <= self.without.end
        {
            return None;
        }
        let at = range.start;
        let found = text.get(range.clone())?.find(self.closer);
        if found.is_none() {
            self.without = range;
        }
        found.map(|k| k + at)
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
    /// No unescaped `]` follows this offset.
    no_label_from: Option<usize>,
    /// What the last failed search for a link destination left open.
    unclosed_parens: Vec<usize>,
    /// The last label a `%%` cut: from its start to the `%%` no `]` ends one.
    cut_label: Range<usize>,
    attr_blocks: crate::attr::BlockMemo,
    comments: Vec<(usize, usize)>,
    /// A comment-only line ends an atom opened above it (C2-B-138).
    barriers: Vec<usize>,
    percent_closers: CloserSearch,
    hash_closers: CloserSearch,
    caption_done: bool,
    images: &'r AltImages,
    alts: AltRead,
    /// The open images but those `AltImages` refused.
    open_images: usize,
    /// The open notes in which a caret pair opens for now.
    notes_open: usize,
    notes: &'r Notes,
    /// Caret pairs read so far that opened.
    carets: usize,
    /// Open brackets with `demotes`.
    demoting_open: usize,
    /// C2-I-089 tie-break: caret pairs before this offset open nothing.
    demote_until: usize,
    pass_notes: PassNotes,
    /// Open brackets with `probes`.
    probes_open: usize,
    /// Text notes a closing bracket ended; each keeps its depth (C2-I-118).
    text_notes_gone: usize,
    /// Text notes on `brackets`.
    text_notes_open: usize,
    own: OwnReads,
    stacks: Option<Vec<OpenStack>>,
    i: usize,
}

/// Bounds the passes that narrow the notes in which a caret pair opens nothing (C2-I-089).
pub(super) const MAX_PASSES: usize = 8;

/// What one pass read.
pub(super) struct Read<'a> {
    pub(super) out: Scanned<'a>,
    pub(super) alts: AltRead,
}

pub(super) fn scan_pass<'a>(
    c: &Content<'_, 'a>,
    env: &Env<'_, 'a>,
    toks: Vec<Tok<'a>>,
    bufs: &mut Bufs,
    known: usize,
    images: &AltImages,
    notes: &Notes,
) -> (Read<'a>, PassNotes) {
    let mut stacks = bufs.stacks.take();
    if let Some(stacks) = &mut stacks {
        stacks.clear();
    }
    let mut s = Scanner::new(c, env, toks, bufs, images, notes);
    s.comments = std::mem::take(&mut bufs.comments);
    s.comments.clear();
    s.stacks = stacks;
    // `known` bytes hold no form start: `step` would be false on each of them.
    if known > 0 && known <= s.b.len() {
        s.text_from = Some(0);
        s.i = known;
    }
    while s.advance() {}
    s.flush();
    s.finish_brackets();
    bufs.stacks = s.stacks.take();
    let read = Read {
        out: Scanned {
            toks: std::mem::take(&mut s.toks),
            comments: std::mem::take(&mut s.comments),
        },
        alts: std::mem::take(&mut s.alts),
    };
    let notes = std::mem::take(&mut s.pass_notes);
    s.hand_back(bufs);
    (read, notes)
}

fn comment_only_starts(text: &str, starts: &mut Vec<usize>) {
    starts.clear();
    if !text.contains("%%") {
        return;
    }
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        if crate::syntax::comment_only(line.trim_start_matches([' ', '\t'])) {
            starts.push(at);
        }
        at += line.len();
    }
}

/// The first bytes `Scanner::step` reads a form at.
static FORM_START: ByteSet = ByteSet::new(
    b"\\\n`!$\x7b%<@#:[^]*/",
    tables::BRACED_MARKS.as_bytes(),
    None,
);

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
    /// A scanner at the start of `c`, with the buffers `hand_back` returns.
    #[inline]
    fn new(
        c: &'r Content<'e, 'a>,
        env: &'r Env<'e, 'a>,
        mut toks: Vec<Tok<'a>>,
        bufs: &mut Bufs,
        images: &'r AltImages,
        notes: &'r Notes,
    ) -> Self {
        let t = c.text.as_str();
        toks.clear();
        let mut brackets = std::mem::take(&mut bufs.brackets);
        brackets.clear();
        let mut open_delims = std::mem::take(&mut bufs.open_delims);
        open_delims.clear();
        let mut barriers = std::mem::take(&mut bufs.barriers);
        comment_only_starts(t, &mut barriers);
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
            no_label_from: None,
            unclosed_parens: Vec::new(),
            cut_label: 0..0,
            attr_blocks: crate::attr::BlockMemo::default(),
            comments: Vec::new(),
            barriers,
            percent_closers: CloserSearch::new("%}"),
            hash_closers: CloserSearch::new("#}"),
            caption_done: env.kind != ContentKind::Caption,
            images,
            alts: AltRead::default(),
            open_images: 0,
            notes_open: 0,
            notes,
            carets: 0,
            demoting_open: 0,
            demote_until: 0,
            pass_notes: PassNotes::default(),
            probes_open: 0,
            text_notes_gone: 0,
            text_notes_open: 0,
            own: OwnReads::default(),
            stacks: None,
            i: 0,
        }
    }

    #[inline]
    fn hand_back(&mut self, bufs: &mut Bufs) {
        bufs.brackets = std::mem::take(&mut self.brackets);
        bufs.open_delims = std::mem::take(&mut self.open_delims);
        bufs.barriers = std::mem::take(&mut self.barriers);
    }

    /// Starts over at `at` with `depth` constructs open around it. What earlier reads found out
    /// about the text itself stays.
    fn restart(&mut self, at: usize, depth: usize, demote_until: usize) {
        self.i = at;
        self.text_from = None;
        self.toks.clear();
        self.brackets.clear();
        self.open_delims.clear();
        self.comments.clear();
        self.last_star = None;
        self.last_slash = None;
        self.open_images = 0;
        self.notes_open = 0;
        self.carets = 0;
        self.demote_until = demote_until;
        self.pass_notes = PassNotes::default();
        self.text_notes_gone = depth;
        self.text_notes_open = 0;
    }

    /// Reads the next form or text; false at the end.
    #[inline]
    fn advance(&mut self) -> bool {
        if self.i >= self.b.len() {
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
            Some(p) if p.is_ascii_punctuation() => {
                self.push(
                    i,
                    i + 2,
                    K::Text {
                        val: Some(p.to_string()),
                        plain: false,
                    },
                );
            }
            Some(_) => return false,
        }
        true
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
        true
    }

    fn code(&mut self, v0: usize, at: usize, kind: CodeKind) -> bool {
        let span = atoms::code_span(self.t.get(..self.atom_limit(at)).unwrap_or(self.t), at);
        if !span.closed {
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
        self.attr_blocks.parse(self.t, i)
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
        let limit = self.atom_limit(i);
        self.percent_closers.find(self.t, i + 2..limit)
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

    fn atom_limit(&self, at: usize) -> usize {
        let i = self.barriers.partition_point(|&start| start <= at);
        self.barriers.get(i).copied().unwrap_or(self.t.len())
    }

    fn editorial(&mut self) -> bool {
        let i = self.i;
        let limit = self.atom_limit(i);
        let Some(k) = self.hash_closers.find(self.t, i + 2..limit) else {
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
        self.i = start;
        self.leaf(start, end, node, false);
        true
    }

    /// C2-I-024, C2-I-074: whether an open image keeps the `%%` at `at` as alt source.
    fn in_image_alt(&mut self, at: usize) -> bool {
        let keeps = self.keeps_percent(at);
        if keeps {
            self.alts.kept.push(Kept {
                at,
                in_label: false,
            });
            self.alts.lines.keep(self.entries());
        }
        keeps
    }

    fn keeps_percent(&mut self, at: usize) -> bool {
        let in_image = self.open_images > 0;
        let keeps = self.images.keeps(at, in_image, &self.alts, self.t);
        if !keeps
            && !self.alts.lines.is_empty()
            && self.images.is_new_comment(at, &self.alts)
            && self.hides_brackets(at)
        {
            // An image that is open once a line above is settled may keep it.
            self.alts.lines.forget();
        }
        keeps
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
            let name = self.t.get(i + 1..br).unwrap_or("").to_string();
            return self.push_bracket(i, br + 1, BKind::Ext(name));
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
        if self.at(i + 1) == Some(b'^') && !self.caret_demoted(i) {
            self.open_caret(i);
            return self.footnote_ref(i);
        }
        self.push_bracket(i, i + 1, BKind::Plain)
    }

    /// C2-I-089: a caret pair here opens nothing.
    fn caret_demoted(&self, i: usize) -> bool {
        self.demoting_open > 0 || i < self.demote_until
    }

    /// C2-I-089: `^[`; a tie-break opener is text, both characters.
    fn note_open(&mut self, i: usize) -> bool {
        if self.caret_demoted(i) {
            if self.notes.candidates.contains_key(&i) {
                self.pass_notes.swallowed.push(i);
            }
            return false;
        }
        if let Some(&end) = self.notes.tie.get(&i) {
            self.demote_until = self.demote_until.max(end);
            self.flush();
            self.text_from = Some(i);
            self.i = i + 2;
            return true;
        }
        if self.notes.settled.contains(&i) {
            return self.push_bracket(i, i + 2, BKind::TextNote);
        }
        self.open_caret(i);
        self.push_bracket(i, i + 2, BKind::Footnote)
    }

    fn open_caret(&mut self, i: usize) {
        self.carets += 1;
        if self.notes_open > 0 {
            self.alts.caret_in_note.get_or_insert(i);
        }
    }

    /// C2-I-087: `[^label]`; with no label the `[` is text.
    fn footnote_ref(&mut self, i: usize) -> bool {
        if let Label::Ok(e, end) = self.label(i + 2) {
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

    /// A label from `at`; once no `]` follows, none follows later either.
    fn label(&mut self, at: usize) -> Label {
        if self.no_label_from.is_some_and(|n| n <= at) {
            return Label::End;
        }
        let mut l = if self.cut_label.contains(&at) {
            Label::Unclosed(self.cut_label.end)
        } else {
            atoms::label(self.t, at, self.comments_on())
        };
        if let Label::Unclosed(comment) = l {
            self.cut_label = at..comment;
            if self.keeps_percent(comment) {
                l = atoms::label(self.t, at, false);
                if matches!(l, Label::Ok(..)) {
                    self.alts.kept.push(Kept {
                        at: comment,
                        in_label: true,
                    });
                    self.alts.lines.keep(Depth::default());
                }
            } else {
                if self.images.is_new_comment(comment, &self.alts) {
                    // The label may end on a later line.
                    self.alts.lines.forget();
                }
                self.alts.cut.insert(comment);
            }
        }
        if matches!(l, Label::End) {
            self.no_label_from = Some(at);
        }
        l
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
        let probes = (kind == BKind::Plain && self.demoting_open > 0)
            .then(|| v0.wrapping_sub(1))
            .filter(|&at| self.at(at) == Some(b'^') && self.notes.probes(at));
        if self.own.on {
            self.own.open();
            // Only swallowed notes stand between it and the demoting note,
            // so read on its own it opens where the demoting note did.
            if let Some(at) = probes
                && open == self.own.base + 1 + self.probes_open
                && self.own.ceiling() > 0
            {
                self.own.add(at);
            }
        }
        // A settled note keeps the depth entry it took when it was pushed.
        if open >= self.env.depth_cap && kind != BKind::TextNote {
            self.alts.capped.get_or_insert(v0);
            self.pass_notes.capped_image |= matches!(kind, BKind::Image { .. })
                && self
                    .brackets
                    .iter()
                    .filter(|b| b.kind == BKind::Footnote)
                    .take(MAX_PASSES / 2)
                    .count()
                    == MAX_PASSES / 2;
            self.flush();
            self.text_from = Some(v0);
            self.i = v1;
            return true;
        }
        let tok = self.push(v0, v1, K::Pending);
        if matches!(kind, BKind::Image { .. }) {
            self.alts.openers.push(Opener {
                start: v1,
                depth: open,
                carets: self.carets,
            });
            self.open_images += usize::from(self.images.may_form(v1));
        }
        let demotes = kind == BKind::Footnote && self.notes.demotes(v0);
        if kind == BKind::Footnote {
            self.notes_open += 1;
            self.pass_notes.read.insert(v0, None);
        }
        if demotes && self.demoting_open == 0 {
            self.own.start(open, self.env.depth_cap);
        }
        self.demoting_open += usize::from(demotes);
        self.probes_open += usize::from(probes.is_some());
        self.text_notes_open += usize::from(kind == BKind::TextNote);
        self.brackets.push(Bracket {
            tok,
            kind,
            start: v0,
            carets: self.carets,
            demotes,
            probes,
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
            self.alts.lines.close(None);
            return false;
        }
        self.end_text_notes();
        let Some(top) = self.brackets.pop() else {
            return false;
        };
        self.alts.lines.close(Some(self.brackets.len()));
        let i = self.i;
        if self.own.on {
            self.own.close();
        }
        if matches!(top.kind, BKind::Image { .. }) {
            self.alts.closed.push((top.inner, i));
            self.open_images -= usize::from(self.images.may_form(top.inner));
        }
        self.notes_open -= usize::from(top.kind == BKind::Footnote);
        self.demoting_open -= usize::from(top.demotes);
        self.probes_open -= usize::from(top.probes.is_some());
        if top.demotes && self.demoting_open == 0 {
            // Its swallowed notes would read on with caret pairs that open.
            self.own.on = false;
            self.own.drop_groups();
        }
        let consumed = match top.kind.clone() {
            BKind::Footnote => {
                self.alts.lines.close_note();
                self.pass_notes.read.insert(top.start, Some(i + 1));
                if self.carets > top.carets {
                    self.pass_notes.caret_closed.push((top.start, i + 1));
                } else {
                    self.pass_notes.closed.push((top.start, i + 1));
                }
                self.form(&top, i, i + 1, Kind::InlineFootnote, None);
                true
            }
            BKind::Ext(name) => {
                self.form(&top, i, i + 1, Kind::Extension(name), None);
                true
            }
            BKind::Plain | BKind::Image { .. } | BKind::TextNote => {
                let kept = self.alts.kept.last();
                self.alts.closing = matches!(top.kind, BKind::Image { .. })
                    && kept.is_some_and(|kept| kept.at > top.inner);
                self.close_pair(&top, i);
                self.alts.closing = false;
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
            if self.own.on {
                self.own.close();
            }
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
        atoms::link_tail(self.t, i, cell, &mut self.unclosed_parens)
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
        if let Label::Ok(e, end) = self.label(i + 2) {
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
        while let Some((next, e)) = self.attr_block(end) {
            block.merge(next);
            end = e;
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
        self.alts.formed.push(top.inner..i);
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
        if self.own.on {
            self.own.unclosed(&mut self.pass_notes.failed);
        }
        for top in self.brackets.drain(..) {
            if top.kind == BKind::Footnote && !top.demotes {
                let open = (top.start, self.t.len());
                if self.carets > top.carets {
                    self.pass_notes.caret_unclosed.push(open);
                } else {
                    self.pass_notes.unclosed.push(open);
                }
            }
            if top.demotes {
                self.pass_notes.failed.push(top.start);
            }
            if let Some(start) = top.probes {
                self.pass_notes.failed.push(start);
            }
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

    /// An open delimiter takes depth the own readings do not count.
    fn own_delim(&mut self) {
        if !self.own.groups.is_empty() {
            self.own.drop_groups();
        }
    }

    fn depth_base(&self) -> usize {
        self.brackets.last().map_or(0, |b| b.delim_base)
    }

    /// C2-I-118: the entries open on the bracket and the delimiter stack.
    fn depth(&self) -> usize {
        self.brackets.len() + self.open_delims.len() + self.text_notes_gone
    }

    fn depth_room(&mut self) -> bool {
        let open = self.depth();
        self.alts.peak = self.alts.peak.max(open);
        open < self.env.depth_cap
    }

    fn log_stack(&mut self) {
        let Some(stacks) = &self.stacks else {
            return;
        };
        if stacks.last().is_some_and(|last| self.i < last.at + STACK_GAP) {
            return;
        }
        let stack = OpenStack {
            at: self.i,
            count: self.depth(),
            openers: self.openers(),
        };
        if let Some(stacks) = &mut self.stacks {
            stacks.push(stack);
        }
    }

    /// Text that opens the open entries again, in their order. No closer takes the braced mark that
    /// stands for a text note which is gone.
    fn openers(&self) -> String {
        let mut out = "{=a ".repeat(self.text_notes_gone);
        let mut from = 0;
        for bracket in &self.brackets {
            let words = [("x*y ", bracket.last_star), ("x/y ", bracket.last_slash)];
            self.reopen_marks(from..bracket.delim_base, words, &mut out);
            from = bracket.delim_base;
            out.push_str(match bracket.kind {
                BKind::Plain => "[a ",
                BKind::Image { .. } => "![a ",
                BKind::Footnote | BKind::TextNote => "^[a ",
                BKind::Ext(_) => ":x[a ",
            });
        }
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
        if self.depth_room() {
            self.own_delim();
            self.open_delims.push(DepthMark {
                mark,
                braced: true,
                at,
            });
            true
        } else {
            false
        }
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
        } else if can_open && self.depth_room() {
            self.own_delim();
            self.open_delims.push(DepthMark {
                mark,
                braced: false,
                at,
            });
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
