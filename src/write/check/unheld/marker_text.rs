//! C2-W-016: the item of a lone CR is written as its bare marker, which the parse reads as text with the items behind
//! it. An escape in those items gives none of them back.

use super::super::super::node::{
    N, children, has, is_break, is_inline_parent, kind, pos_field, text, trees_equal,
};
use super::super::super::state::{PLACE_COLUMNS, Writer};
use super::super::Chunk;
use super::super::blank_paragraphs::{disappears_at_lf, starts_at_lone_cr};
use super::Starts;
use crate::ast::NodeKind;
use crate::hash::AddrSet;
use crate::view::V;
use std::collections::HashMap;

/// What the parse reads on the lines behind the marker of a lone CR.
#[derive(Default)]
pub(super) struct MarkerText<'p> {
    /// The lines behind the marker in the paragraph that reads it as text.
    lines: AddrSet<i64>,
    /// The inline content of each line.
    inlines: HashMap<i64, Vec<Piece<'p>>>,
    /// The lines that share an inline node with another line.
    crossed: AddrSet<i64>,
    /// Whether a paragraph goes on below its lone CR, which leaves the escapes of the items behind it in place.
    goes_on: bool,
}

impl<'p> MarkerText<'p> {
    /// Reads the text behind the empty markers of the paragraphs `written` at their places.
    pub(super) fn read(
        starts: &Starts,
        written: &[(N<'_>, usize)],
        parsed: V<'p>,
        offset: i64,
    ) -> Self {
        let mut found = Self::default();
        let mut empty: Vec<usize> = written
            .iter()
            .filter(|(node, place)| place % PLACE_COLUMNS > 0 && starts_at_lone_cr(*node))
            .map(|(_, place)| *place)
            .collect();
        if empty.is_empty() || written.iter().any(|(node, _)| holds_cr_text(*node)) {
            return found;
        }
        found.goes_on = written
            .iter()
            .any(|(node, _)| starts_at_lone_cr(*node) && !disappears_at_lf(*node));
        empty.sort_unstable();
        for (&start, paragraph) in &starts.paragraph_lines {
            // A paragraph that starts at the place itself, or behind it, holds no marker in front of it.
            let Ok(first) = usize::try_from(start) else {
                continue;
            };
            let after = first * PLACE_COLUMNS + paragraph.column;
            let next = empty.partition_point(|place| *place <= after);
            if let Some(place) = empty.get(next) {
                let line = i64::try_from(place / PLACE_COLUMNS).unwrap_or(i64::MAX - 1);
                found.lines.extend(line + 1..=paragraph.end);
            }
        }
        if !found.lines.is_empty() {
            found.read_inlines(parsed, offset);
        }
        found
    }

    fn read_inlines(&mut self, node: V<'p>, offset: i64) {
        for block in children(node) {
            if kind(block) != NodeKind::Paragraph {
                if !is_inline_parent(block) {
                    self.read_inlines(block, offset);
                }
                continue;
            }
            for inline in children(block).iter().filter(|n| !is_break(Some(*n))) {
                let line = |field| pos_field(inline, field).map(|line| line - offset);
                let (Some(start), Some(end)) = (line("startLine"), line("endLine")) else {
                    continue;
                };
                if start == end {
                    push_piece(inline, self.inlines.entry(start).or_default());
                } else {
                    self.crossed.extend(start..=end);
                }
            }
        }
    }

    /// Whether the paragraph `e`, written at `place`, is text behind such a marker that needs no escape: its line opens
    /// nothing behind its own marker, and the parse reads the content of `e` there.
    pub(super) fn holds(&self, w: &Writer<'_>, e: N<'_>, place: usize) -> bool {
        let line = i64::try_from(place / PLACE_COLUMNS).unwrap_or(0);
        !self.goes_on
            && self.lines.contains(&line)
            && !starts_at_lone_cr(e)
            && self.holds_inlines(e, line)
            && !opens_behind_marker(w, place)
    }

    /// Whether the paragraph `e`, written at `place`, is text behind such a marker that the parse reads otherwise. The
    /// comparison of the blocks stops in front of it.
    pub(super) fn differs(&self, e: N<'_>, place: usize) -> bool {
        let line = i64::try_from(place / PLACE_COLUMNS).unwrap_or(0);
        let own = line + i64::from(starts_at_lone_cr(e));
        !disappears_at_lf(e) && self.lines.contains(&own) && !self.holds_inlines(e, line)
    }

    fn holds_inlines(&self, e: N<'_>, first: i64) -> bool {
        let mut line = first;
        let mut inlines = Vec::new();
        for node in children(e) {
            if is_break(Some(node)) {
                let is_marker = line == first && starts_at_lone_cr(e);
                if !is_marker && !self.reads_as(line, &inlines) {
                    return false;
                }
                line += 1;
                inlines.clear();
            } else {
                push_piece(node, &mut inlines);
            }
        }
        self.reads_as(line, &inlines)
    }

    /// Whether the parse reads `expected` on `line`, behind the text of a marker or a prefix.
    fn reads_as(&self, line: i64, expected: &[Piece<'_>]) -> bool {
        if self.crossed.contains(&line) {
            return false;
        }
        let read = self.inlines.get(&line).map_or(&[][..], Vec::as_slice);
        let (read, expected) = match (read, expected) {
            ([Piece::Text(read), rest @ ..], [Piece::Text(text), expected @ ..]) => {
                if !read.ends_with(text.as_str()) {
                    return false;
                }
                (rest, expected)
            }
            ([Piece::Text(_), rest @ ..], _) => (rest, expected),
            _ => (read, expected),
        };
        read.len() == expected.len() && read.iter().zip(expected).all(|(a, b)| a.equals(b))
    }
}

/// A run of text, or one other inline node, on a line.
enum Piece<'p> {
    Text(String),
    Node(V<'p>),
}

impl Piece<'_> {
    fn equals(&self, other: &Piece<'_>) -> bool {
        match (self, other) {
            (Piece::Text(a), Piece::Text(b)) => a == b,
            (Piece::Node(a), Piece::Node(b)) => trees_equal(*a, *b),
            _ => false,
        }
    }
}

fn push_piece<'p>(node: V<'p>, pieces: &mut Vec<Piece<'p>>) {
    if kind(node) != NodeKind::Text {
        pieces.push(Piece::Node(node));
    } else if let Some(Piece::Text(run)) = pieces.last_mut() {
        run.push_str(text(node));
    } else {
        pieces.push(Piece::Text(text(node).to_owned()));
    }
}

/// Whether the written line at `place` opens a block, or a task box, where a list marker stands in front of it.
fn opens_behind_marker(w: &Writer<'_>, place: usize) -> bool {
    let line = w.lines.get(place / PLACE_COLUMNS);
    let Some(line) = line.and_then(|line| line.get(place % PLACE_COLUMNS..)) else {
        return false;
    };
    let chunk = Chunk::new(format!("- {line}\n"));
    let item = children(chunk.read(w, None))
        .first()
        .and_then(|list| children(list).first());
    item.is_some_and(|item| {
        let first = children(item).first();
        has(item, "task") || first.is_some_and(|block| kind(block) != NodeKind::Paragraph)
    })
}

/// Whether the paragraph `node` holds a CR beside other text, which can move the lines of its group. The lone CR of its
/// first line joins the line ending.
fn holds_cr_text(node: V<'_>) -> bool {
    let first = usize::from(starts_at_lone_cr(node));
    kind(node) == NodeKind::Paragraph
        && (children(node).iter().skip(first))
            .any(|kid| kind(kid) == NodeKind::Text && text(kid).contains('\r'))
}
