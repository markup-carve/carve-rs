//! C2-I-077 for lint: whether a line comment starts inside a label that its text would close. The
//! reader answers it: the content is read again with the comment as text (the ruling on carve#8399).

use super::token::{K, Kind, Sort, Tok};
use super::{ContentKind, Join, Piece, with_scanned_tokens};
use crate::ast::{ImageRefForm, LinkRefForm, Node};
use crate::chars::is_flank_space;
use std::ops::Range;

/// The second reads of one content cover at most this many times its length, so the cost stays linear.
const READS: usize = 16;

/// One inline content whose line comments are asked for in source order.
pub(crate) struct LabelContent {
    /// The pieces without their padding, joined by line feeds.
    text: String,
    kind: ContentKind,
    /// The content and source offset of each piece.
    starts: Vec<(usize, usize)>,
    /// Stands for the first percent sign of the comment asked for.
    marker: Option<char>,
    openers: Openers,
    budget: usize,
}

impl LabelContent {
    /// The content that `lines` give, in offsets of `source`.
    pub(crate) fn new(source: &str, lines: &[Range<usize>], kind: ContentKind) -> Self {
        let (text, starts, openers) =
            with_scanned_tokens(source, &pieces(lines), kind, |scanned, content, _, _| {
                let text = content.text.clone();
                let starts = content.piece_starts().collect();
                let openers = Openers::of(&scanned.toks, &text);
                (text, starts, openers)
            });
        Self {
            marker: ('\u{fdd0}'..='\u{fdef}').find(|&mark| !text.contains(mark)),
            budget: READS * text.len(),
            text,
            kind,
            starts,
            openers,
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
        let mut window = self.openers.window(start, end, self.text.len());
        if let Some(rest) = self.budget.checked_sub(window.len()) {
            self.budget = rest;
        } else {
            window = window.start.max(line)..end;
        }
        self.key_holds_comment(&window, &(start..end))
    }

    fn key_holds_comment(&self, window: &Range<usize>, comment: &Range<usize>) -> bool {
        let part = |range: Range<usize>| self.text.get(range).unwrap_or("");
        let Some(marker) = self.marker else {
            return false;
        };
        let mut text = String::with_capacity(window.len() + marker.len_utf8());
        text.push_str(part(window.start..comment.start));
        push_as_text(&mut text, part(comment.clone()), marker);
        text.push_str(part(comment.end..window.end));
        let mut at = 0;
        let lines: Vec<_> = text
            .split('\n')
            .map(|line| {
                let start = at;
                at += line.len() + 1;
                start..start + line.len()
            })
            .collect();
        with_scanned_tokens(&text, &pieces(&lines), self.kind, |scanned, _, _, _| {
            scanned
                .toks
                .iter()
                .filter_map(|token| label_key(&token.k))
                .any(|key| key.contains(marker))
        })
    }
}

/// The offset behind the last `|` of a table line that stands in no atom.
pub(crate) fn behind_last_bar(line: &str) -> usize {
    let whole = 0..line.len();
    with_scanned_tokens(line, &pieces(&[whole]), ContentKind::LineBlockLine, |scanned, _, _, _| {
        let bar = |token: &Tok<'_>| match token.k {
            K::Text { val: None, .. } => line.get(token.v0..token.v1)?.rfind('|').map(|at| token.v0 + at + 1),
            _ => None,
        };
        scanned.toks.iter().rev().find_map(bar).unwrap_or(0)
    })
}

fn pieces(lines: &[Range<usize>]) -> Vec<Piece> {
    lines
        .iter()
        .map(|line| Piece {
            start: line.start,
            end: line.end,
            join: Join::Line,
        })
        .collect()
}

/// Adds a line comment such that no line comment starts in it. The second percent sign stays, since
/// it may be part of a `%}`.
fn push_as_text(text: &mut String, comment: &str, marker: char) {
    let mut before = Some(' ');
    let mut mark = marker;
    for (at, char) in comment.char_indices() {
        if comment[at..].starts_with("%%") && before.is_some_and(is_flank_space) {
            text.push(mark);
            mark = 'x';
        } else {
            text.push(char);
        }
        before = Some(char);
    }
}

/// The key of a full reference or a footnote reference.
fn label_key<'t>(token: &'t K<'_>) -> Option<&'t str> {
    match token {
        K::Leaf {
            node: Node::FootnoteRef(reference),
            ..
        } => Some(reference.key),
        K::Leaf {
            node: Node::Image(image),
            ..
        } if image.ref_form == Some(ImageRefForm::Full) => image.key,
        K::Open {
            kind: Kind::Link(link),
            ..
        } if link.form == Some(LinkRefForm::Full) => link.key.as_deref(),
        _ => None,
    }
}

/// What stands open in front of a place in the content as the reader read it.
struct Openers {
    /// The ends of the stretches outside every bracket: a second read may start at one of them.
    settled: Vec<usize>,
    /// The first `^[` that opened no note; read again it may open one.
    text_note: Option<usize>,
    /// The spans of the notes, in source order.
    notes: Vec<Range<usize>>,
}

impl Openers {
    fn of(tokens: &[Tok<'_>], text: &str) -> Self {
        let mut openers = Self {
            settled: vec![0],
            text_note: None,
            notes: Vec::new(),
        };
        let mut depth = 0_usize;
        for token in tokens {
            match &token.k {
                K::Open {
                    kind,
                    sort: Sort::Bracket,
                    close,
                } => {
                    depth += 1;
                    if *kind == Kind::InlineFootnote
                        && openers.notes.last().is_none_or(|note| note.end <= token.v0)
                    {
                        let end = tokens.get(*close).map_or(text.len(), |close| close.v1);
                        openers.notes.push(token.v0..end);
                    }
                }
                K::Close { .. } => depth = depth.saturating_sub(1),
                K::Break { .. } if depth == 0 => openers.settle(token.v1),
                K::Text { val: None, .. } => openers.read_text(text, token, &mut depth),
                _ => {}
            }
        }
        openers
    }

    fn read_text(&mut self, text: &str, token: &Tok<'_>, depth: &mut usize) {
        let source = text.get(token.v0..token.v1).unwrap_or("");
        for (at, char) in source.char_indices() {
            match char {
                '[' => {
                    *depth += 1;
                    if source[..at].ends_with('^') {
                        self.text_note.get_or_insert(token.v0 + at - 1);
                    }
                }
                ']' => *depth = depth.saturating_sub(1),
                _ if *depth == 0 && is_flank_space(char) => {
                    self.settle(token.v0 + at + char.len_utf8());
                }
                _ => {}
            }
        }
    }

    /// Behind a `^[` that is text no place is settled.
    fn settle(&mut self, at: usize) {
        if self.text_note.is_none() {
            self.settled.push(at);
        }
    }

    /// The part of the content that decides about the comment from `start` to `end`.
    fn window(&self, start: usize, end: usize, content_end: usize) -> Range<usize> {
        let settled = self.settled.partition_point(|&at| at <= start);
        let from = settled.checked_sub(1).and_then(|at| self.settled.get(at)).copied().unwrap_or(0);
        let next = self.notes.partition_point(|note| note.end <= start);
        let in_note = self.notes.get(next).is_some_and(|note| note.start < start)
            || self.text_note.is_some_and(|note| note < start);
        from..if in_note { content_end } else { end }
    }
}
