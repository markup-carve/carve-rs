//! C2-I-077 for lint: whether a line comment starts inside a label that its text would close. The
//! reader answers it: the content is read again with the comment as text (the ruling on carve#8399).

use super::scan::{Bufs, Depth};
use super::token::{K, Kind, Sort, Tok};
use super::content::Content;
use super::{ContentKind, Join, Piece, with_scanned_tokens};
use crate::ast::{ImageRefForm, LinkRefForm, Node};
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
        scan(&raw.join("\n"), kind, Bufs::with_depths(), |tokens, content, depths| Self {
            budget: READS * content.text.len(),
            text: content.text.clone(),
            kind,
            starts: starts(lines, content),
            openers: Openers::of(tokens, &content.text, depths),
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
        let mut window = if self.text.get(line..start).is_some_and(is_blank_line) {
            0..self.text.len()
        } else {
            self.openers.window(start, end, self.text.len())
        };
        if self.may_reach_cap(&window, start..end) {
            window.start = 0;
        }
        let mut open = String::new();
        if let Some(rest) = self.budget.checked_sub(window.len()) {
            self.budget = rest;
        } else {
            window = self.openers.near(line.min(start.saturating_sub(NEAR)), end, &window);
            if self.may_reach_cap(&window, start..end) {
                open = self.openers.stand_ins(window.start, &self.text);
            }
        }
        self.label_holds_comment(&open, &window, &(start..end))
    }

    /// C2-I-118: whether the entries open in front of `window`, those that open in it and the marks
    /// of the comment may reach the cap.
    fn may_reach_cap(&self, window: &Range<usize>, comment: Range<usize>) -> bool {
        let open = self.openers.depth(window.start);
        let opens = |byte: &&u8| **byte == b'[' || BRACED_MARKS.as_bytes().contains(byte);
        let text = self.text.get(comment).unwrap_or("");
        let marks = text.as_bytes().iter().filter(opens).count();
        open > 0 && open + self.openers.changes(window) + marks >= INLINE_DEPTH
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
    inspect: impl FnOnce(&[Tok<'_>], &Content<'_, '_>, Vec<Depth>) -> R,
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
        inspect(&scanned.toks, content, scratch.scan.depths.take().unwrap_or_default())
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
    /// The first `^[` that opened no note; read again it may open one.
    text_note: Option<usize>,
    /// The spans of the notes, in source order.
    notes: Vec<Range<usize>>,
    /// Each `![` that is no image, and the last end of a bracket of that kind up to it.
    images: Vec<Range<usize>>,
    depths: Vec<Depth>,
}

impl Openers {
    fn of(tokens: &[Tok<'_>], text: &str, depths: Vec<Depth>) -> Self {
        let mut openers = Self {
            settled: vec![0],
            spaces: vec![0],
            text_note: None,
            notes: Vec::new(),
            images: Vec::new(),
            depths,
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
                K::Text { val: None, .. } => openers.read_text(text, token, &mut open),
                _ => {}
            }
        }
        openers.images_reach_on();
        openers
    }

    /// How many entries stand open in front of `at`.
    fn depth(&self, at: usize) -> usize {
        let last = self.changes_until(at).checked_sub(1);
        last.and_then(|last| self.depths.get(last)).map_or(0, |depth| depth.open)
    }

    /// How often an entry opened or closed in `window`.
    fn changes(&self, window: &Range<usize>) -> usize {
        self.changes_until(window.end) - self.changes_until(window.start)
    }

    fn changes_until(&self, at: usize) -> usize {
        self.depths.partition_point(|depth| depth.at < at)
    }

    /// The openers that stand open in front of `at`, for a read that starts there. A star stands in
    /// for each one that opened too far back to look for.
    fn stand_ins(&self, at: usize, text: &str) -> String {
        let mut missing = self.depth(at);
        let mut openers = Vec::new();
        let changes = self.depths.get(..self.changes_until(at)).unwrap_or(&[]);
        for change in changes.iter().rev().take(4 * INLINE_DEPTH) {
            if let Some((start, end)) = change.opener
                && change.open == missing
            {
                openers.push(text.get(start..end).unwrap_or("*"));
                missing -= 1;
            }
        }
        openers.extend(std::iter::repeat_n("*", missing));
        openers.iter().rev().flat_map(|opener| [*opener, "a "]).collect()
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
                        self.text_note.get_or_insert(start - 1);
                    }
                    let image = before == Some('!');
                    open.push(image.then_some(self.images.len()));
                    if image {
                        self.images.push(start..text.len());
                    }
                }
                ']' => {
                    let image = open.pop().flatten().and_then(|at| self.images.get_mut(at));
                    if let Some(image) = image {
                        image.end = token.v0 + at;
                    }
                }
                _ if is_flank_space(char) => {
                    self.settle(token.v0 + at + char.len_utf8(), open);
                }
                _ => {}
            }
        }
    }

    /// Behind a `^[` that is text no place is settled.
    fn settle(&mut self, at: usize, open: &[Option<usize>]) {
        self.spaces.push(at);
        if open.is_empty() && self.text_note.is_none() {
            self.settled.push(at);
        }
    }

    /// The part of the content that decides about the comment from `start` to `end`.
    fn window(&self, start: usize, end: usize, content_end: usize) -> Range<usize> {
        let from = last_until(&self.settled, start);
        let next = self.notes.partition_point(|note| note.end <= start);
        let in_note = self.notes.get(next).is_some_and(|note| note.start < start)
            || self.text_note.is_some_and(|note| note < start);
        // C2-I-074: an image that closes behind the comment takes the brackets in it as its alt text.
        let images = self.images.partition_point(|image| image.start < start);
        let in_image = images.checked_sub(1).and_then(|at| self.images.get(at));
        let runs_on = in_note || in_image.is_some_and(|image| start < image.end);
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
