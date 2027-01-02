//! C2-I-077 for lint: whether a line comment starts inside a label that its text would close. The
//! reader answers it: the content is read again with the comment as text (the ruling on carve#8399).

use super::atom_ends::AtomEnds;
use super::scan::{Bufs, ContentLog, CutLabel, OpenStack, is_plain};
use super::token::{K, Kind, Sort, Tok};
use super::atoms::{Label, comment_start, label};
use super::content::Content;
use super::{ContentKind, Join, Piece, with_scanned_tokens};
use crate::ast::{CommentForm, ImageRefForm, LinkRefForm, Node};
use crate::chars::{is_blank_line, is_flank_space};
use crate::pair_marks::escaped;
use crate::source::Source;
use crate::tables::{BRACED_MARKS, INLINE_DEPTH};
use std::cell::OnceCell;
use std::ops::Range;

/// The second reads of one content cover at most this many times its length, so the cost stays linear.
const READS: usize = 16;
/// Past that limit a comment is read with its line and this much of the content on either side.
const NEAR: usize = 256;

/// What the first read tells about a comment.
#[derive(Clone, Copy, PartialEq, Eq)]
enum FirstRead {
    /// Its text closes a label.
    Closes,
    /// The same for the label that opens here, unless an opener in its text takes that one.
    MayClose,
    Unknown,
}

/// One inline content whose line comments are asked for in source order.
pub(crate) struct LabelContent {
    /// The pieces without their padding, joined by line feeds.
    text: String,
    kind: ContentKind,
    /// The content and source offset of each piece.
    starts: Vec<(usize, usize)>,
    openers: Openers,
    /// The labels that the comments left unclosed.
    cuts: Vec<CutLabel>,
    /// The last `]` with a link tail behind it, which may form an image.
    last_tail: Option<usize>,
    first_note: Option<usize>,
    /// The openers of atoms that a comment-only line ends.
    barred: Vec<usize>,
    /// The last `]` outside the line comments.
    last_closer: Option<usize>,
    budget: usize,
    /// For the comments that `MayClose`, so they take no read from the others.
    opener_budget: usize,
    /// For the reads past the other two that follow an atom further below.
    atom_budget: usize,
    /// For the reads past the first two that look for the end of a note or an image around the label.
    closer_budget: usize,
    /// For the same where no label holds the comment so far, so they take no read from the others.
    later_budget: usize,
    /// Asked for only once one of the first two is used up.
    atom_ends: OnceCell<AtomEnds>,
}

impl LabelContent {
    /// The content that `lines` give, in offsets of `source`.
    pub(crate) fn new(source: &str, lines: &[Range<usize>], kind: ContentKind) -> Self {
        // Only the lines are copied, so many contents do not index the whole document each.
        let raw: Vec<_> = lines
            .iter()
            .map(|line| source.get(line.clone()).unwrap_or(""))
            .collect();
        scan(&raw.join("\n"), kind, Bufs::with_log(), |tokens, content, bufs| {
            let log = bufs.log.take().unwrap_or_default();
            Self::of(lines, kind, tokens, content, log)
        })
    }

    fn of(
        lines: &[Range<usize>],
        kind: ContentKind,
        tokens: &[Tok<'_>],
        content: &Content<'_, '_>,
        log: ContentLog,
    ) -> Self {
        Self {
            budget: READS * content.text.len(),
            opener_budget: READS * content.text.len(),
            atom_budget: READS * content.text.len(),
            closer_budget: READS * content.text.len(),
            later_budget: READS * content.text.len(),
            atom_ends: OnceCell::new(),
            text: content.text.clone(),
            kind,
            starts: starts(lines, content),
            openers: Openers::of(tokens, &content.text, log.stacks),
            cuts: log.cuts,
            first_note: content.text.find("^["),
            last_closer: last_closer(tokens, &content.text),
            last_tail: content.text.rfind("](").max(content.text.rfind("][")),
            barred: log.barred,
        }
    }

    /// Whether the line comment at `comment` (source offsets) starts inside a label.
    pub(crate) fn cuts_label(&mut self, comment: &Range<usize>) -> bool {
        let piece = self.starts.partition_point(|&(_, at)| at <= comment.start);
        let Some(&(line, source)) = piece.checked_sub(1).and_then(|at| self.starts.get(at)) else {
            return false;
        };
        let start = line + (comment.start - source);
        let line_end = self.starts.get(piece).map_or(self.text.len(), |next| next.0 - 1);
        let end = line_end.min(line + (comment.end - source));
        // C2-B-138: no atom runs past a line that holds only a comment; as text it bars none.
        let is_line = self.text.get(line..start).is_some_and(is_blank_line);
        let first = if is_line { FirstRead::Unknown } else { self.first_read(&(start..end)) };
        if first == FirstRead::Closes {
            return true;
        }
        let mut window = if is_line {
            0..self.text.len()
        } else {
            self.openers.window(start, end, self.text.len())
        };
        let budget = match first {
            FirstRead::MayClose => &mut self.opener_budget,
            _ => &mut self.budget,
        };
        if !take(budget, window.len()) {
            return self.near_label_holds_comment(line, &(start..end), &window);
        }
        let capped = self.openers.may_reach_cap(&window);
        let open = self.openers.reopen(&mut window, capped);
        let excerpt = Excerpt::new(&self.text, open, window);
        self.read(&excerpt, &(start..end), Bufs::default()).holds
    }

    /// The first label that the comment cut.
    fn cut(&self, comment: &Range<usize>) -> Option<&CutLabel> {
        let first = self.cuts.partition_point(|cut| cut.comment < comment.start);
        self.cuts.get(first).filter(|cut| comment.contains(&cut.comment))
    }

    /// Whether the text of `comment` closes a label as far as the first read shows. It met the label, and
    /// nothing else in the label or behind it opens or closes anything. So only a `]` below may decide
    /// otherwise: it closes a note, in which the label is a bracket or one in front of it pairs
    /// otherwise (C2-I-089), or an image that takes the label as alt text (C2-I-074).
    fn first_read(&self, comment: &Range<usize>) -> FirstRead {
        let Some(cut) = self.cut(comment).filter(|cut| !cut.of_image) else {
            return FirstRead::Unknown;
        };
        let Label::Ok(close, behind) = label(&self.text, cut.inner, false) else {
            return FirstRead::Unknown;
        };
        let part = |range: Range<usize>| self.text.get(range).unwrap_or("");
        // At the depth cap a bracket in a note finds no entry, so the `]` of the label may close it. The
        // passes differ in what stands open, but no more than the marks in front.
        let may_be_full = self.openers.marks_until(comment.end) >= INLINE_DEPTH;
        let may_be_in_note = self.first_note.is_some_and(|note| note < cut.inner);
        let may_close_note = may_be_in_note
            && (may_be_full || self.last_closer >= Some(comment.end));
        let may_be_alt = self.last_tail >= Some(comment.end) && self.openers.in_image(cut.inner);
        let closes = is_plain(part(cut.inner..cut.comment))
            && behind <= comment.end
            && is_plain(part(behind..comment.end))
            && !may_close_note
            && !may_be_alt;
        // In a note the label may be a bracket. Then what opens in the comment may take a `%%` below as
        // text and show a `]` behind it. Only an image and the atoms that run over lines do.
        let text = part(cut.comment..close);
        let may_open = may_be_in_note && (text.contains(['`', '{']) || text.contains("!["));
        match (closes, may_open) {
            (false, _) => FirstRead::Unknown,
            (true, true) => FirstRead::MayClose,
            (true, false) => FirstRead::Closes,
        }
    }

    /// The read past the budgets: from a little in front of the label to a little behind the next `]`.
    /// The entries that the first read had open in front are open here too. It reads on while an atom
    /// or a note or an image in front of the comment ends further below. Each comment asked for holds a `]`, so
    /// the first stretches do not overlap, and budgets bound the others: the cost stays linear.
    fn near_label_holds_comment(&mut self, line: usize, comment: &Range<usize>, window: &Range<usize>) -> bool {
        let label = self.cut(comment).map_or(line, |cut| cut.inner - 1);
        // No other comment asks for the text in front of such an atom: each line ends those above it.
        let atom = self.atom_ends().first_over(&self.text, &self.barred, comment.start).unwrap_or(line);
        // An image may take a comment above as text, and with it the `[` of a label in it.
        let first = self.atom_ends().open_brackets(comment.start).first().copied().unwrap_or(line);
        let from = line.min(comment.start.saturating_sub(NEAR)).min(label).min(atom).min(first);
        let mut window = self.openers.last_space(from).max(window.start)..window.end;
        let runs_on = window.end > comment.end;
        let open = self.openers.reopen(&mut window, true);
        // The bracket that may decide.
        let mut decider = comment.end;
        if runs_on {
            decider = self.next_closer(comment.end);
            window.end = self.line_end(decider + NEAR);
        }
        let mut excerpt = Excerpt::new(&self.text, open, window);
        loop {
            let read = self.read(&excerpt, comment, Bufs::with_atom_log());
            let below = self.atoms_below(&excerpt, &read.unclosed, comment);
            if let Some(end) = below.iter().map(|atom| atom.end).min() {
                let is_open = below.iter().any(|atom| atom.start < decider);
                decider = decider.max(self.next_closer(end));
                excerpt.window.end = self.line_end(end + NEAR);
                if !take(&mut self.atom_budget, excerpt.window.len()) {
                    // Rather a report too many than a comment that cuts a label without one.
                    return read.holds || is_open && self.may_hold(comment);
                }
                continue;
            }
            let may_close = read.has_open_image || self.last_closer >= Some(excerpt.window.end);
            if !(runs_on && read.is_enclosed && may_close) {
                return read.holds;
            }
            let Some(closer) = self.atom_ends().bracket(excerpt.window.end) else {
                return read.holds;
            };
            // At least twice the text, so that a note without an end takes few reads.
            let end = closer.max(excerpt.window.end + excerpt.window.len());
            excerpt.window.end = self.line_end(end + NEAR);
            let budget = if read.holds { &mut self.closer_budget } else { &mut self.later_budget };
            if !take(budget, excerpt.window.len()) {
                return read.holds;
            }
        }
    }

    /// Whether a label may open in front of the comment: at a `[^`, or at a `[` behind a `]`.
    fn may_hold(&self, comment: &Range<usize>) -> bool {
        let text = self.text.as_bytes();
        let mut openers = self.atom_ends().open_brackets(comment.start).iter();
        openers.any(|&at| {
            text.get(at + 1) == Some(&b'^') || at.checked_sub(1).and_then(|last| text.get(last)) == Some(&b']')
        })
    }

    /// The next `]` from `at` on, or `at` where none follows.
    fn next_closer(&self, at: usize) -> usize {
        self.atom_ends().bracket(at).unwrap_or(at)
    }

    /// The atoms that the `unclosed` openers start and that end below the excerpt. They hide what stands
    /// in them.
    fn atoms_below(&self, excerpt: &Excerpt, unclosed: &[usize], comment: &Range<usize>) -> Vec<Range<usize>> {
        let openers = unclosed.iter().filter_map(|opener| opener.checked_sub(excerpt.front.len()));
        let atoms = openers.filter_map(|opener| {
            let start = excerpt.window.start + opener;
            let closer = self.atom_ends().closer(&self.text, start, comment.start)?;
            Some(start..closer.end)
        });
        atoms.filter(|atom| atom.end > excerpt.window.end).collect()
    }

    fn atom_ends(&self) -> &AtomEnds {
        self.atom_ends.get_or_init(|| AtomEnds::of(&self.text))
    }

    /// The end of the line that holds `at`. Only an atom that the scan logs as unclosed and a label run
    /// over it.
    fn line_end(&self, at: usize) -> usize {
        let next = self.starts.partition_point(|&(line, _)| line <= at);
        self.starts.get(next).map_or(self.text.len(), |line| line.0 - 1)
    }

    /// Reads the excerpt with the comment as text.
    fn read(&self, excerpt: &Excerpt, comment: &Range<usize>, bufs: Bufs) -> ExcerptRead {
        let text = excerpt.text(&self.text, comment);
        let at = excerpt.front.len() + comment.start - excerpt.window.start;
        scan(&text, self.kind, bufs, |tokens, _, bufs| {
            let log = bufs.atoms.take().unwrap_or_default();
            let holds = tokens
                .iter()
                .filter_map(|token| labeled(token, tokens))
                .filter(|label| label.start < at && at < label.end)
                // A label holds no `]`, so one behind the comment ends the alt text of an image.
                .any(|label| closers(text.get(at..label.end - 1).unwrap_or("")).next().is_none());
            ExcerptRead {
                holds,
                is_enclosed: log.open.is_some_and(|open| open < at),
                has_open_image: log.has_open_image,
                unclosed: log.unclosed,
            }
        })
    }
}

/// Takes a read of `len` bytes from `budget`; false where it does not last.
fn take(budget: &mut usize, len: usize) -> bool {
    let rest = budget.checked_sub(len);
    *budget = rest.unwrap_or(*budget);
    rest.is_some()
}

/// What the read of an excerpt shows.
struct ExcerptRead {
    /// Whether a label holds the comment.
    holds: bool,
    /// Whether a note or an image in front of the comment is still open at the end.
    is_enclosed: bool,
    has_open_image: bool,
    /// The openers that found no closer, where the scan logs them.
    unclosed: Vec<usize>,
}

/// A part of a content that is read on its own.
struct Excerpt {
    /// Opens what stands open in front.
    front: String,
    window: Range<usize>,
}

impl Excerpt {
    fn new(content: &str, front: &str, mut window: Range<usize>) -> Self {
        // A scan drops the spaces at the start of its text.
        let text = content.get(window.clone()).unwrap_or("");
        if front.is_empty() {
            window.start += text.len() - text.trim_start_matches([' ', '\t']).len();
        }
        Self { front: front.to_owned(), window }
    }

    /// The text to read, with the comment as text.
    fn text(&self, content: &str, comment: &Range<usize>) -> String {
        let part = |range: Range<usize>| content.get(range).unwrap_or("");
        [
            &self.front,
            part(self.window.start..comment.start),
            &as_text(part(comment.clone())),
            part(comment.end..self.window.end),
        ]
        .concat()
    }
}

/// The last `]` in `text` that stands in no line comment.
fn last_closer(tokens: &[Tok<'_>], text: &str) -> Option<usize> {
    let is_comment = |token: &&Tok<'_>| {
        matches!(&token.k, K::Leaf { node: Node::Comment(comment), .. } if comment.form == CommentForm::Line)
    };
    let mut comments = tokens.iter().rev().filter(is_comment).peekable();
    let mut closers = text.rmatch_indices(']').map(|(at, _)| at);
    closers.find(|&at| {
        while comments.next_if(|comment| comment.v0 > at).is_some() {}
        comments.peek().is_none_or(|comment| comment.v1 <= at)
    })
}

/// The content offset and the source offset of each line, both behind its padding.
fn starts(lines: &[Range<usize>], content: &Content<'_, '_>) -> Vec<(usize, usize)> {
    let mut joined = 0;
    lines
        .iter()
        .zip(content.piece_starts())
        .map(|(line, (at, raw))| {
            let source = line.start + (raw - joined);
            joined += line.len() + 1;
            (at, source)
        })
        .collect()
}

/// Scans `text`, whose lines are the pieces of one content.
fn scan<R>(
    text: &str,
    kind: ContentKind,
    bufs: Bufs,
    inspect: impl FnOnce(&[Tok<'_>], &Content<'_, '_>, &mut Bufs) -> R,
) -> R {
    let mut at = 0;
    let pieces: Vec<_> = text
        .split('\n')
        .map(|line| {
            let start = at;
            at += line.len() + 1;
            Piece {
                start,
                end: start + line.len(),
                join: Join::Line,
            }
        })
        .collect();
    let source = Source::original_text(text);
    with_scanned_tokens(&source, &pieces, kind, bufs, |scanned, content, _, scratch| {
        inspect(&scanned.toks, content, &mut scratch.scan)
    })
}

/// A line comment changed such that no line comment starts in it. The second percent sign stays,
/// since it may be part of a `%}`.
fn as_text(comment: &str) -> String {
    let mut before = Some(' ');
    let text = comment.char_indices().map(|(at, char)| {
        let opens = comment[at..].starts_with("%%") && before.is_some_and(is_flank_space);
        before = Some(char);
        if opens { 'x' } else { char }
    });
    text.collect()
}

/// The span of a footnote reference, of the end of a link with a full reference from its `]` on, or
/// of an image with a full reference.
fn labeled<'a>(token: &Tok<'a>, tokens: &[Tok<'a>]) -> Option<Range<usize>> {
    let token = match &token.k {
        K::Leaf {
            node: Node::FootnoteRef(_),
            ..
        } => token,
        K::Leaf {
            node: Node::Image(image),
            ..
        } if image.ref_form == Some(ImageRefForm::Full) => token,
        K::Open {
            kind: Kind::Link(link),
            close,
            ..
        } if link.form == Some(LinkRefForm::Full) => tokens.get(*close)?,
        _ => return None,
    };
    Some(token.v0..token.v1)
}

/// The alt text of an image as written, given the `alt` without its backslashes (C2-I-074).
fn alt_source<'t>(text: &'t str, image: &Tok<'_>, alt: Option<&str>) -> &'t str {
    let source = text.get(image.v0 + 2..image.v1).unwrap_or("");
    let mut chars = source.char_indices().peekable();
    for _ in alt.unwrap_or("").chars() {
        let escape = chars.next().is_some_and(|(_, char)| char == '\\');
        if escape {
            chars.next_if(|(_, char)| char.is_ascii_punctuation());
        }
    }
    let end = chars.peek().map_or(source.len(), |&(at, _)| at);
    &source[..end]
}

/// Whether an image that formed may form otherwise in a second read. A line comment in the alt text
/// takes the rest of its line, so it leaves an image that goes on below; or a note there settles
/// otherwise.
fn may_read_otherwise(alt: &str) -> bool {
    // Directly behind the opener a `%%` is text (C2-I-023).
    let mut signs = alt.match_indices("%%").map(|(at, _)| at);
    let comment = signs.find(|&at| at > 0 && comment_start(alt, at));
    comment.is_some_and(|at| alt.contains("^[") || alt[at..].contains('\n'))
}

/// The offsets of the `]` that no backslash escapes.
pub(crate) fn closers(text: &str) -> impl DoubleEndedIterator<Item = usize> + '_ {
    text.match_indices(']')
        .map(|(at, _)| at)
        .filter(|&at| !escaped(text, at))
}

/// What stands open in front of a place in the content as the reader read it.
struct Openers {
    /// The ends of the stretches outside every bracket: a second read may start at one of them.
    settled: Vec<usize>,
    /// The places behind whitespace in text, also inside brackets.
    spaces: Vec<usize>,
    /// The first place whose brackets may pair otherwise in a second read, up to the end: a `^[`
    /// that opened no note, or a comment behind a `![`, which a second read may take as alt text.
    unsettled: Option<usize>,
    /// The spans of the notes, in source order.
    notes: Vec<Range<usize>>,
    /// Each `![` that is no image, and the last end of a bracket of that kind up to it.
    images: Vec<Range<usize>>,
    /// How many of `images` no `]` has closed so far.
    open_images: usize,
    stacks: Vec<OpenStack>,
    /// The places that may open an entry, also those in a comment, which a second read may show.
    marks: Vec<usize>,
}

impl Openers {
    fn of(tokens: &[Tok<'_>], text: &str, stacks: Vec<OpenStack>) -> Self {
        let mut openers = Self {
            settled: vec![0],
            spaces: vec![0],
            unsettled: None,
            notes: Vec::new(),
            images: Vec::new(),
            open_images: 0,
            stacks,
            marks: text
                .bytes()
                .enumerate()
                .filter(|(_, byte)| *byte == b'[' || BRACED_MARKS.as_bytes().contains(byte))
                .map(|(at, _)| at)
                .collect(),
        };
        // The open brackets, each with its place in `images`.
        let mut open: Vec<Option<usize>> = Vec::new();
        for token in tokens {
            match &token.k {
                K::Open {
                    kind,
                    sort: Sort::Bracket,
                    close,
                } => {
                    open.push(None);
                    if *kind == Kind::InlineFootnote
                        && openers.notes.last().is_none_or(|note| note.end <= token.v0)
                    {
                        let end = tokens.get(*close).map_or(text.len(), |close| close.v1);
                        openers.notes.push(token.v0..end);
                    }
                }
                K::Close { .. } => {
                    open.pop();
                }
                K::Break { .. } => openers.settle(token.v1, &open),
                K::Leaf {
                    node: Node::Comment(comment),
                    ..
                } if comment.form == CommentForm::Line && openers.open_images > 0 => {
                    openers.unsettled.get_or_insert(token.v0);
                }
                K::Leaf {
                    node: Node::Image(image),
                    ..
                } if may_read_otherwise(alt_source(text, token, image.alt)) => {
                    openers.unsettled.get_or_insert(token.v0);
                }
                K::Text { val: None, .. } => openers.read_text(text, token, &mut open),
                _ => {}
            }
        }
        openers.images_reach_on();
        openers
    }

    /// The last logged stack that is not behind `at`.
    fn stack(&self, at: usize) -> Option<&OpenStack> {
        let next = self.stacks.partition_point(|stack| stack.at <= at);
        next.checked_sub(1).and_then(|last| self.stacks.get(last))
    }

    /// Moves a `capped` window back to the last logged stack and gives the text that opens its
    /// entries again.
    fn reopen(&self, window: &mut Range<usize>, capped: bool) -> &str {
        if !capped {
            return "";
        }
        let stack = self.stack(window.start);
        window.start = stack.map_or(0, |stack| stack.at);
        stack.map_or("", |stack| &stack.openers)
    }

    /// C2-I-118: whether the entries in front of `window` and in it may reach the cap.
    fn may_reach_cap(&self, window: &Range<usize>) -> bool {
        let (from, open) = self.stack(window.start).map_or((0, 0), |stack| (stack.at, stack.count));
        open + self.marks_until(window.end) - self.marks_until(from) >= INLINE_DEPTH
    }

    fn marks_until(&self, end: usize) -> usize {
        self.marks.partition_point(|&at| at < end)
    }

    fn images_reach_on(&mut self) {
        let mut end = 0;
        for image in &mut self.images {
            end = end.max(image.end);
            image.end = end;
        }
    }

    fn read_text(&mut self, text: &str, token: &Tok<'_>, open: &mut Vec<Option<usize>>) {
        let source = text.get(token.v0..token.v1).unwrap_or("");
        for (at, char) in source.char_indices() {
            match char {
                '[' => {
                    let start = token.v0 + at;
                    let before = text[..start].chars().next_back();
                    if before == Some('^') {
                        self.unsettled.get_or_insert(start - 1);
                    }
                    let image = before == Some('!');
                    open.push(image.then_some(self.images.len()));
                    if image {
                        self.images.push(start..text.len());
                        self.open_images += 1;
                    }
                }
                ']' => {
                    let image = open.pop().flatten().and_then(|at| self.images.get_mut(at));
                    if let Some(image) = image {
                        image.end = token.v0 + at;
                        self.open_images -= 1;
                    }
                }
                _ if is_flank_space(char) => {
                    self.settle(token.v0 + at + char.len_utf8(), open);
                }
                _ => {}
            }
        }
    }

    /// Behind an unsettled place none is settled.
    fn settle(&mut self, at: usize, open: &[Option<usize>]) {
        self.spaces.push(at);
        if open.is_empty() && self.unsettled.is_none() {
            self.settled.push(at);
        }
    }

    /// Whether an image opener that formed nothing is open at `at`.
    fn in_image(&self, at: usize) -> bool {
        let next = self.images.partition_point(|image| image.start < at);
        let last = next.checked_sub(1).and_then(|last| self.images.get(last));
        last.is_some_and(|image| at < image.end)
    }

    /// The part of the content that decides about the comment from `start` to `end`.
    fn window(&self, start: usize, end: usize, content_end: usize) -> Range<usize> {
        let from = last_until(&self.settled, start);
        let next = self.notes.partition_point(|note| note.end <= start);
        let unsettled = self.notes.get(next).is_some_and(|note| note.start < start)
            || self.unsettled.is_some_and(|note| note < start);
        // C2-I-074: an image that closes behind the comment takes the brackets in it as its alt text.
        let runs_on = unsettled || self.in_image(start);
        from..if runs_on { content_end } else { end }
    }

    /// The last place behind whitespace up to `at`.
    fn last_space(&self, at: usize) -> usize {
        last_until(&self.spaces, at)
    }
}

/// The last of the ascending `places` that is not behind `at`; 0 when all are.
fn last_until(places: &[usize], at: usize) -> usize {
    let next = places.partition_point(|&place| place <= at);
    next.checked_sub(1).and_then(|last| places.get(last)).copied().unwrap_or(0)
}
