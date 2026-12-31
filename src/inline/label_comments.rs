//! C2-I-077 for lint: whether a line comment starts inside a label that its text would close. The
//! reader answers it: the content is read again with the comment as text (the ruling on carve#8399).

use super::scan::{Bufs, CutLabel, OpenStack, ScanLog, is_plain, starts_no_atom};
use super::token::{K, Kind, Sort, Tok};
use super::atoms::{Label, comment_start, label};
use super::content::Content;
use super::{ContentKind, Join, Piece, with_scanned_tokens};
use crate::ast::{CommentForm, ImageRefForm, LinkRefForm, Node};
use crate::chars::{is_blank_line, is_flank_space};
use crate::pair_marks::escaped;
use crate::source::Source;
use crate::tables::{BRACED_MARKS, INLINE_DEPTH};
use std::ops::Range;

/// The second reads of one content cover at most this many times its length, so the cost stays linear.
const READS: usize = 16;
/// Past that limit a comment is read with its line and this much of the content on either side.
const NEAR: usize = 256;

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
    far: FarClosers,
    budget: usize,
}

impl LabelContent {
    /// The content that `lines` give, in offsets of `source`.
    pub(crate) fn new(source: &str, lines: &[Range<usize>], kind: ContentKind) -> Self {
        // Only the lines are copied, so many contents do not index the whole document each.
        let raw: Vec<_> = lines
            .iter()
            .map(|line| source.get(line.clone()).unwrap_or(""))
            .collect();
        scan(&raw.join("\n"), kind, Bufs::with_log(), |tokens, content, log| Self {
            budget: READS * content.text.len(),
            text: content.text.clone(),
            kind,
            starts: starts(lines, content),
            openers: Openers::of(tokens, &content.text, log.stacks),
            cuts: log.cuts,
            far: FarClosers::of(&content.text),
        })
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
        if !is_line && self.closes_apart(&(start..end)) {
            return true;
        }
        let mut window = if is_line {
            0..self.text.len()
        } else {
            self.openers.window(start, end, self.text.len())
        };
        let capped = self.openers.may_reach_cap(&window);
        let mut open = self.openers.reopen(&mut window, capped);
        if let Some(rest) = self.budget.checked_sub(window.len()) {
            self.budget = rest;
        } else {
            let from = line.min(start.saturating_sub(NEAR));
            window = self.openers.near(from, end, &window);
            open = self.openers.reopen(&mut window, capped);
        }
        self.label_holds_comment(open, &window, &(start..end))
    }

    /// Whether the first read shows that the text of `comment` closes a label. It met the label, and
    /// nothing else in it or behind it changes how the brackets of the next lines pair, so the rest of
    /// the content reads alike. Only a note around the label may turn it into a bracket (C2-I-089), or an
    /// image take it as alt text (C2-I-074).
    fn closes_apart(&self, comment: &Range<usize>) -> bool {
        let first = self.cuts.partition_point(|cut| cut.comment < comment.start);
        let Some(cut) = self.cuts.get(first).filter(|cut| cut.apart && comment.contains(&cut.comment)) else {
            return false;
        };
        let Label::Ok(_, behind) = label(&self.text, cut.inner, false) else {
            return false;
        };
        let part = |range: Range<usize>| self.text.get(range).unwrap_or("");
        // An entry that only one of the reads leaves open matters to a `]` that closes one above.
        let is_alike = if self.far.last < Some(comment.start) { starts_no_atom } else { is_plain };
        behind <= comment.end
            && is_alike(part(cut.inner..cut.comment))
            && is_alike(part(behind..comment.end))
            // The `]` of the label itself is the only one that closes nothing behind it.
            && FarClosers::of(part(behind - 1..comment.end)).last == Some(0)
            && !self.openers.in_note(cut.inner)
            && (self.far.last_tail < Some(comment.end) || !self.openers.in_image(cut.inner))
    }

    /// Reads `window` behind `open`, with the comment as text.
    fn label_holds_comment(&self, open: &str, window: &Range<usize>, comment: &Range<usize>) -> bool {
        let part = |range: Range<usize>| self.text.get(range).unwrap_or("");
        let text = [
            open,
            part(window.start..comment.start),
            &as_text(part(comment.clone())),
            part(comment.end..window.end),
        ]
        .concat();
        let at = open.len() + comment.start - window.start;
        scan(&text, self.kind, Bufs::default(), |tokens, _, _| {
            tokens
                .iter()
                .filter_map(|token| labeled(token, tokens))
                .filter(|label| label.start < at && at < label.end)
                // A label holds no `]`, so one behind the comment ends the alt text of an image.
                .any(|label| closers(text.get(at..label.end - 1).unwrap_or("")).next().is_none())
        })
    }
}

/// Each `]` that may close what opened above its line. A `[` counts for one of its own only where
/// surely no escape, atom, label or link tail takes it.
#[derive(Default)]
struct FarClosers {
    last: Option<usize>,
    /// The last one with a link tail behind it, which may form an image.
    last_tail: Option<usize>,
}

impl FarClosers {
    fn of(text: &str) -> Self {
        let mut far = Self::default();
        let mut start = 0;
        for line in text.split('\n') {
            far.read_line(line, start);
            start += line.len() + 1;
        }
        far
    }

    fn read_line(&mut self, line: &str, start: usize) {
        let bytes = line.as_bytes();
        let has_atoms = line.contains(['\\', '`', '{', '<']);
        let mut open = 0_usize;
        // Up to the next `]`, also behind the end of a link tail.
        let mut is_taken = false;
        for (at, byte) in bytes.iter().enumerate() {
            let next = bytes.get(at + 1);
            match byte {
                b'[' if !has_atoms && !is_taken => {
                    open += 1;
                    is_taken = next == Some(&b'^') || line[..at].ends_with(']');
                }
                b'(' if line[..at].ends_with(']') => is_taken = true,
                b']' => {
                    is_taken = false;
                    if open > 0 {
                        open -= 1;
                        continue;
                    }
                    self.last = Some(start + at);
                    if matches!(next, Some(b'(' | b'[')) {
                        self.last_tail = self.last;
                    }
                }
                _ => {}
            }
        }
    }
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
    inspect: impl FnOnce(&[Tok<'_>], &Content<'_, '_>, ScanLog) -> R,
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
        inspect(&scanned.toks, content, scratch.scan.log.take().unwrap_or_default())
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
        let until = |end: usize| self.marks.partition_point(|&at| at < end);
        open + until(window.end) - until(from) >= INLINE_DEPTH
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

    /// Whether a note is open at `at`.
    fn in_note(&self, at: usize) -> bool {
        let next = self.notes.partition_point(|note| note.end <= at);
        self.notes.get(next).is_some_and(|note| note.start < at)
    }

    /// The part of the content that decides about the comment from `start` to `end`.
    fn window(&self, start: usize, end: usize, content_end: usize) -> Range<usize> {
        let from = last_until(&self.settled, start);
        let unsettled = self.in_note(start)
            || self.unsettled.is_some_and(|note| note < start);
        // C2-I-074: an image that closes behind the comment takes the brackets in it as its alt text.
        let runs_on = unsettled || self.in_image(start);
        from..if runs_on { content_end } else { end }
    }

    /// The part of `window` from `start` to a little behind `end`, cut at whitespace.
    fn near(&self, start: usize, end: usize, window: &Range<usize>) -> Range<usize> {
        let from = last_until(&self.spaces, start).max(window.start);
        let to = last_until(&self.spaces, end + NEAR).max(end).min(window.end);
        from..if end + NEAR < window.end { to } else { window.end }
    }
}

/// The last of the ascending `places` that is not behind `at`; 0 when all are.
fn last_until(places: &[usize], at: usize) -> usize {
    let next = places.partition_point(|&place| place <= at);
    next.checked_sub(1).and_then(|last| places.get(last)).copied().unwrap_or(0)
}
