//! C2-I-077: the line comments that start inside a reference label.

use super::data_model::quoted_start;
use super::{Holder, Range, Ranges};
use crate::inline::ContentKind;
use crate::inline::label_comments::{LabelContent, behind_last_bar};
use crate::pair_marks::escaped;
use std::collections::HashSet;

/// The start offsets of the line comments that leave a label unclosed.
pub(super) fn comments_in_labels(source: &str, positions: &Ranges<'_>) -> HashSet<usize> {
    let mut found = HashSet::new();
    let mut open: Option<(Place, LabelContent)> = None;
    let mut floor = 0;
    let mut comments: Vec<_> = positions
        .all
        .iter()
        .filter(|range| range.kind == "comment" && range.form_line)
        .collect();
    comments.sort_unstable_by_key(|comment| comment.start);
    for comment in comments {
        let from = std::mem::replace(&mut floor, comment.end);
        if !may_cut_label(source, from, comment) {
            continue;
        }
        let Some(place) = Place::of(source, comment, positions) else {
            continue;
        };
        let (_, content) = match &mut open {
            Some(known) if known.0 == place => known,
            other => {
                let content = place.content(source);
                other.insert((place, content))
            }
        };
        if content.cuts_label(&(comment.start..comment.end)) {
            found.insert(comment.start);
        }
    }
    found
}

/// Whether the comment holds a `]` and a label could be open in front of it. A label ends at a `]`
/// and at a line comment, so only what stands behind the last of them counts; `from` ends the
/// comment before this one.
fn may_cut_label(source: &str, from: usize, comment: &Range<'_>) -> bool {
    let text = source.get(comment.start..comment.end).unwrap_or("");
    if closers(text).next().is_none() {
        return false;
    }
    let before = source.get(from..comment.start).unwrap_or("");
    match closers(before).next_back().and_then(|at| before.get(at + 1..)) {
        Some(behind) => behind.starts_with('[') || behind.contains("[^"),
        None => before.contains("[^"),
    }
}

/// The offsets of the `]` that no backslash escapes.
fn closers(text: &str) -> impl DoubleEndedIterator<Item = usize> + '_ {
    text.match_indices(']')
        .map(|(at, _)| at)
        .filter(|&at| !escaped(text, at))
}

/// The node that holds the inline content of a comment.
enum Leaf<'p, 'a> {
    /// A node with a position of its own.
    Placed(&'p Range<'a>),
    /// A cell of the table that continues on another row; such a cell has no position.
    SplitCell(&'p Range<'a>),
    /// The table itself: the comment stands behind the last cell of a row.
    Table,
    /// A title, a leaf extension or a snippet: its line is read.
    Line,
}

impl<'p, 'a> Leaf<'p, 'a> {
    fn of(comment: &Range<'_>, positions: &'p Ranges<'a>) -> Self {
        let mut split = false;
        for (holder, range) in holders(comment, positions) {
            let Some(range) = range else {
                split = true;
                continue;
            };
            match range.kind {
                "table" if split => return Self::SplitCell(range),
                "table" => return Self::Table,
                "paragraph" | "heading" | "caption" | "definition_term" | "line" | "table_cell"
                | "cell_paragraph"
                    if !holder.title && !split =>
                {
                    return Self::Placed(range);
                }
                _ => {}
            }
        }
        Self::Line
    }
}

/// The holders around a comment, the innermost first, each with the range of its node.
fn holders<'p, 'a>(
    comment: &Range<'_>,
    positions: &'p Ranges<'a>,
) -> impl Iterator<Item = (&'p Holder, Option<&'p Range<'a>>)> {
    let up = |at: Option<u32>| positions.holders.get(at? as usize);
    std::iter::successors(up(comment.holder), move |holder| up(holder.up))
        .map(|holder| (holder, holder.range.and_then(|at| positions.all.get(at as usize))))
}

/// The source of an inline content.
#[derive(PartialEq, Eq)]
struct Place {
    start: usize,
    end: usize,
    kind: ContentKind,
    /// The quotes around the content.
    quotes: usize,
}

impl Place {
    /// `None` for a comment behind the last cell of a table row.
    fn of(source: &str, comment: &Range<'_>, positions: &Ranges<'_>) -> Option<Self> {
        let before = source.get(..comment.start).unwrap_or("");
        let line = before.rfind('\n').map_or(0, |feed| feed + 1);
        let (start, end, kind) = match Leaf::of(comment, positions) {
            Leaf::Table => return None,
            Leaf::Placed(leaf) if comment.start < leaf.end => {
                (leaf.start, leaf.end, content_kind(leaf.kind))
            }
            Leaf::Placed(leaf) if leaf.end > line => return None,
            Leaf::SplitCell(table) if comment.start < table.end => {
                let start = line + behind_last_bar(before.get(line..).unwrap_or(""));
                (start, comment.end, ContentKind::Cell)
            }
            Leaf::Placed(_) | Leaf::SplitCell(_) | Leaf::Line => {
                (line, comment.end, ContentKind::Paragraph)
            }
        };
        let quotes = holders(comment, positions)
            .filter(|(_, range)| range.is_some_and(|range| range.kind == "block_quote"))
            .count();
        Some(Self {
            start,
            end,
            kind,
            quotes,
        })
    }

    fn content(&self, source: &str) -> LabelContent {
        let mut at = self.start;
        let lines: Vec<_> = source
            .get(self.start..self.end)
            .unwrap_or("")
            .split('\n')
            .map(|line| {
                let prefix = if at == self.start { 0 } else { quoted_start(line, self.quotes) };
                let piece = at + prefix..at + line.len();
                at += line.len() + 1;
                piece
            })
            .collect();
        LabelContent::new(source, &lines, self.kind)
    }
}

fn content_kind(node: &str) -> ContentKind {
    match node {
        "table_cell" | "cell_paragraph" => ContentKind::Cell,
        _ => ContentKind::Paragraph,
    }
}
