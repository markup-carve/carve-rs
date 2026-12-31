//! C2-I-077: the line comments that start inside a reference label.

use super::content_lines::ContentLines;
use super::data_model::quoted_start;
use super::{Holder, Range, Ranges};
use crate::block::shapes::leaf_extension;
use crate::block::table::separators;
use crate::inline::ContentKind;
use crate::inline::label_comments::{LabelContent, closers};
use std::cell::OnceCell;
use std::collections::HashSet;

/// The start offsets of the line comments that leave a label unclosed.
pub(super) fn comments_in_labels(source: &str, positions: &Ranges<'_>) -> HashSet<usize> {
    let mut found = HashSet::new();
    let mut open: Option<(Place, LabelContent)> = None;
    let mut line = Line::default();
    // Read only for a candidate in a content of several lines.
    let blocks = OnceCell::new();
    // The comment before.
    let mut before = 0..0;
    let mut comments: Vec<_> = positions
        .all
        .iter()
        .filter(|range| range.kind == "comment" && range.form_line)
        .collect();
    comments.sort_unstable_by_key(|comment| comment.start);
    for comment in comments {
        let before = std::mem::replace(&mut before, comment.start..comment.end);
        line.advance(source, before.end, comment.start);
        if !may_cut_label(source, before.start, comment) {
            continue;
        }
        let Some(place) = Place::of(source, comment, positions, &mut line) else {
            continue;
        };
        let several = line.start > place.start || comment.end < place.end;
        let blocks = (several && place.prefixed).then(|| blocks.get_or_init(|| ContentLines::new(source)));
        if blocks.is_some_and(|blocks| blocks.ends_label(percent_signs(source, comment))) {
            continue;
        }
        let (_, content) = match &mut open {
            Some(known) if known.0 == place => known,
            other => {
                let content = place.content(source, blocks.and_then(|blocks| blocks.around(comment.start)));
                other.insert((place, content))
            }
        };
        if content.cuts_label(&(comment.start..comment.end)) {
            found.insert(comment.start);
        }
    }
    found
}

/// Where the `%%` of a line comment stands: its range may start at the blank before.
fn percent_signs(source: &str, comment: &Range<'_>) -> usize {
    let text = source.get(comment.start..comment.end).unwrap_or("");
    comment.start + text.find("%%").unwrap_or(0)
}

/// Whether the comment holds a `]` and a label could be open in front of it. A label ends at a `]`
/// and at a line comment, so only what stands behind the last of them counts. `from` starts the
/// comment before this one: the image that this one's text closes takes that one as alt text
/// (C2-I-074), and the label may open in it.
fn may_cut_label(source: &str, from: usize, comment: &Range<'_>) -> bool {
    let text = source.get(comment.start..comment.end).unwrap_or("");
    if closers(text).next().is_none() {
        return false;
    }
    let before = source.get(from..comment.start).unwrap_or("");
    match closers(before).next_back().and_then(|at| before.get(at + 1..)) {
        Some(behind) => behind.starts_with('[') || may_open_note_label(behind),
        None => may_open_note_label(before),
    }
}

/// Whether a `[^` in `text` may open a footnote reference. The bracket of an image opener does not,
/// but a backslash may take the `!` from it.
fn may_open_note_label(text: &str) -> bool {
    text.match_indices("[^").any(|(at, _)| {
        let front = text.get(..at).unwrap_or("");
        front.strip_suffix('!').is_none_or(|front| front.ends_with('\\'))
    })
}

/// The node that holds the inline content of a comment.
enum Leaf<'p, 'a> {
    /// A node with a position of its own.
    Placed(&'p Range<'a>),
    /// A cell of the table that continues on another row; such a cell has no position.
    SplitCell(&'p Range<'a>),
    /// The table itself: the comment stands behind the last cell of a row.
    Table,
    /// A leaf extension, whose label is the content.
    Extension(&'p Range<'a>),
    /// A title or a snippet: its line is read.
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
                "leaf_extension" => return Self::Extension(range),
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

/// The line of the comment asked for last. A row may hold a comment per cell, so its bars are kept.
#[derive(Default)]
struct Line {
    start: usize,
    bars: Option<Vec<usize>>,
}

impl Line {
    /// Moves on from a place on the line to the line of `to`.
    fn advance(&mut self, source: &str, from: usize, to: usize) {
        if let Some(feed) = source.get(from..to).and_then(|text| text.rfind('\n')) {
            self.start = from + feed + 1;
            self.bars = None;
        }
    }

    /// Where the cell that holds `at` starts.
    fn cell_start(&mut self, source: &str, at: usize) -> usize {
        let bars = self.bars.get_or_insert_with(|| {
            let rest = source.get(self.start..).unwrap_or("");
            separators(rest.split('\n').next().unwrap_or(""))
        });
        let next = bars.partition_point(|bar| self.start + bar < at);
        let bar = next.checked_sub(1).and_then(|last| bars.get(last));
        bar.map_or(self.start, |bar| self.start + bar + 1)
    }
}

/// The source of an inline content.
#[derive(PartialEq, Eq)]
struct Place {
    start: usize,
    end: usize,
    kind: ContentKind,
    /// The quotes around the content.
    quotes: usize,
    /// Whether only the block pass tells its lines: a heading, caption or term ends by column, a lazy
    /// line in a quote keeps its `>`, and attribute lines may stand above the first line. Any other
    /// line has only blanks in front.
    prefixed: bool,
}

impl Place {
    /// `None` for a comment behind the last cell of a table row.
    fn of(source: &str, comment: &Range<'_>, positions: &Ranges<'_>, row: &mut Line) -> Option<Self> {
        let line = row.start;
        let (start, end, kind) = match Leaf::of(comment, positions) {
            Leaf::Table => return None,
            Leaf::Placed(leaf) if comment.start < leaf.end => {
                (leaf.start, leaf.end, content_kind(leaf.kind))
            }
            Leaf::Placed(leaf) if leaf.end > line => return None,
            Leaf::SplitCell(table) if comment.start < table.end => {
                let start = row.cell_start(source, comment.start);
                (start, comment.end, ContentKind::Cell)
            }
            Leaf::Extension(leaf) => {
                // The node starts at the attribute lines above the extension.
                let text = source.get(leaf.start.max(line)..leaf.end)?;
                let text = text.trim_start_matches([' ', '\t', '>']);
                let start = leaf.end - text.len();
                let marks = leaf_extension(text)?;
                let label = start + marks.open + 1..start + marks.close;
                (label.start, label.end, ContentKind::Paragraph)
            }
            Leaf::Placed(_) | Leaf::SplitCell(_) | Leaf::Line => {
                (line, comment.end, ContentKind::Paragraph)
            }
        };
        let mut quotes = 0;
        let mut prefixed = source.get(start..)?.starts_with('{');
        for range in holders(comment, positions).filter_map(|(_, range)| range) {
            quotes += usize::from(range.kind == "block_quote");
            prefixed |= matches!(
                range.kind,
                "block_quote" | "heading" | "caption" | "definition_term"
            );
        }
        Some(Self {
            start,
            end,
            kind,
            quotes,
            prefixed,
        })
    }

    /// The content, whose lines are `lines` where the block pass gave them.
    fn content(&self, source: &str, lines: Option<Vec<std::ops::Range<usize>>>) -> LabelContent {
        let lines = lines.unwrap_or_else(|| self.source_lines(source));
        LabelContent::new(source, &lines, self.kind)
    }

    fn source_lines(&self, source: &str) -> Vec<std::ops::Range<usize>> {
        let mut at = self.start;
        source
            .get(self.start..self.end)
            .unwrap_or("")
            .split('\n')
            .map(|line| {
                let prefix = if at == self.start { 0 } else { quoted_start(line, self.quotes) };
                let piece = at + prefix..at + line.strip_suffix('\r').unwrap_or(line).len();
                at += line.len() + 1;
                piece
            })
            .collect()
    }
}

fn content_kind(node: &str) -> ContentKind {
    match node {
        "table_cell" | "cell_paragraph" => ContentKind::Cell,
        _ => ContentKind::Paragraph,
    }
}
