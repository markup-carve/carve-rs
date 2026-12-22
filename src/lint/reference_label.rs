//! C2-I-077: the line comments that start inside a reference label. Atoms and complete references
//! of the parsed line are read first, so a bracket in one of them pairs with nothing outside it.

use super::{Range, Ranges};
use crate::attr::{BlockMemo, name_char};
use crate::chars::{is_flank_space, is_word};
use crate::pair_marks::escaped;
use crate::view::V;
use std::collections::{HashMap, HashSet};

/// The start offsets of the line comments that leave a label unclosed.
pub(super) fn comments_in_labels(
    source: &str,
    positions: &Ranges<'_>,
    values: &[V<'_>],
) -> HashSet<usize> {
    let candidates = candidates(source, &positions.all);
    if candidates.is_empty() {
        return HashSet::new();
    }
    let closed = ClosedNodes::on_lines_of(&candidates, &positions.all, values);
    candidates
        .into_iter()
        .filter(|candidate| starts_in_label(source, candidate, positions, &closed))
        .map(|candidate| candidate.comment.start)
        .collect()
}

/// A line comment that holds a `]`, behind a bracket that could open a label on its line.
struct Candidate<'r, 'a> {
    comment: &'r Range<'a>,
    line_start: usize,
}

fn candidates<'r, 'a>(source: &str, ranges: &'r [Range<'a>]) -> Vec<Candidate<'r, 'a>> {
    // A table row holds a comment per cell, so the line of the last comment is kept.
    let mut line: Option<Line> = None;
    let mut found = Vec::new();
    for range in ranges {
        if range.kind != "comment" || !range.form_line {
            continue;
        }
        let line = *match &mut line {
            Some(line) if line.number == range.start_line => line,
            other => other.insert(Line::of(source, range)),
        };
        let closes = || {
            let text = source.get(range.start..range.end).unwrap_or("");
            closers(text).next().is_some()
        };
        if line.first_label.is_some_and(|at| at < range.start) && closes() {
            found.push(Candidate {
                comment: range,
                line_start: line.start,
            });
        }
    }
    found
}

#[derive(Clone, Copy)]
struct Line {
    number: usize,
    start: usize,
    /// The first bracket that could open a label.
    first_label: Option<usize>,
}

impl Line {
    fn of(source: &str, comment: &Range<'_>) -> Self {
        let before = source.get(..comment.start).unwrap_or("");
        let start = before.rfind('\n').map_or(0, |end| end + 1);
        let text = source.get(start..).unwrap_or("");
        let text = text.split('\n').next().unwrap_or(text);
        Self {
            number: comment.start_line,
            start,
            first_label: first_label(text).map(|at| start + at),
        }
    }
}

fn first_label(text: &str) -> Option<usize> {
    let footnote = text.find("[^");
    text.find("][").into_iter().chain(footnote).min()
}

/// The inline content that holds a comment.
enum Content {
    /// Content with a position of its own.
    Placed { start: usize, end: usize },
    /// A cell of a table that ends at the offset. The cell continues on another row and has no position.
    SplitCell { table_end: usize },
    /// The table itself: the comment stands behind the last cell of a row.
    Table,
    /// A title, a leaf extension or a snippet: its line starts the scan.
    Line,
}

impl Content {
    fn of(comment: &Range<'_>, positions: &Ranges<'_>) -> Self {
        let up = |at: Option<u32>| positions.holders.get(at? as usize);
        let mut split = false;
        for holder in std::iter::successors(up(comment.holder), |holder| up(holder.up)) {
            let Some(range) = holder.range.and_then(|at| positions.all.get(at as usize)) else {
                split = true;
                continue;
            };
            match range.kind {
                "table" if split => {
                    return Self::SplitCell {
                        table_end: range.end,
                    };
                }
                "table" => return Self::Table,
                "paragraph" | "heading" | "caption" | "definition_term" | "line" | "table_cell"
                | "cell_paragraph"
                    if !holder.title && !split =>
                {
                    return Self::Placed {
                        start: range.start,
                        end: range.end,
                    };
                }
                _ => {}
            }
        }
        Self::Line
    }
}

/// A node whose brackets pair with nothing outside it.
#[derive(Clone, Copy)]
struct ClosedNode<'a> {
    start: usize,
    end: usize,
    kind: &'a str,
}

/// C2-I-072: a shortcut reference is a bracket pair that a label behind it would take, so it is
/// not closed. A line comment is the end of its line and never a node before another comment.
fn is_closed(range: &Range<'_>, value: V<'_>) -> bool {
    match range.kind {
        "code" | "math" | "literal_inline" | "raw_inline" | "autolink" | "symbol" | "span"
        | "inline_extension" | "critic_comment" | "xref" => true,
        "link" | "image" => value.at("refForm") != "shortcut",
        "comment" => value.at("form") != "line",
        _ => false,
    }
}

/// The outermost closed nodes that end on a line, in source order, for each line of a candidate.
struct ClosedNodes<'a>(HashMap<usize, Vec<ClosedNode<'a>>>);

impl<'a> ClosedNodes<'a> {
    fn on_lines_of(candidates: &[Candidate<'_, '_>], ranges: &[Range<'a>], values: &[V<'_>]) -> Self {
        let mut lines: HashMap<usize, Vec<ClosedNode<'a>>> = candidates
            .iter()
            .map(|candidate| (candidate.comment.start_line, Vec::new()))
            .collect();
        for (range, &value) in ranges.iter().zip(values) {
            if is_closed(range, value)
                && let Some(nodes) = lines.get_mut(&range.end_line)
            {
                nodes.push(ClosedNode {
                    start: range.start,
                    end: range.end,
                    kind: range.kind,
                });
            }
        }
        for nodes in lines.values_mut() {
            nodes.sort_by_key(|node| (node.start, std::cmp::Reverse(node.end)));
            let mut end = 0;
            nodes.retain(|node| {
                let outer = node.end > end;
                end = end.max(node.end);
                outer
            });
        }
        Self(lines)
    }

    /// The nodes of `line` that end behind `from` and no later than `to`.
    fn between(&self, line: usize, from: usize, to: usize) -> &[ClosedNode<'a>] {
        let nodes = self.0.get(&line).map_or(&[][..], Vec::as_slice);
        let first = nodes.partition_point(|node| node.end <= from);
        let last = nodes.partition_point(|node| node.end <= to);
        nodes.get(first..last).unwrap_or(&[])
    }
}

fn starts_in_label(
    source: &str,
    &Candidate {
        comment,
        line_start,
    }: &Candidate<'_, '_>,
    positions: &Ranges<'_>,
    closed: &ClosedNodes<'_>,
) -> bool {
    let from = match Content::of(comment, positions) {
        Content::Table => return false,
        Content::Placed { end, .. } if end > line_start && comment.start >= end => return false,
        Content::Placed { start, .. } => line_start.max(start),
        Content::SplitCell { table_end } if comment.start < table_end => {
            let nodes = closed.between(comment.start_line, line_start, comment.start);
            part_start(source, line_start, comment.start, nodes)
        }
        Content::SplitCell { .. } | Content::Line => line_start,
    };
    let Some(before) = source.get(from..comment.start) else {
        return false;
    };
    let nodes = closed.between(comment.start_line, from, comment.start);
    leaves_label_open(before, &masked(source, from, comment.start, nodes))
}

/// Where the part of a split cell that holds `at` starts: behind the last bar outside `nodes`.
fn part_start(source: &str, line_start: usize, at: usize, nodes: &[ClosedNode<'_>]) -> usize {
    let bar_before = |end: usize| {
        let line = source.get(line_start..end)?;
        line.rfind('|').map(|bar| line_start + bar)
    };
    let mut bar = bar_before(at);
    while let Some(found) = bar {
        let node = nodes
            .partition_point(|node| node.start <= found)
            .checked_sub(1)
            .and_then(|last| nodes.get(last))
            .filter(|node| found < node.end);
        bar = match node {
            Some(node) => bar_before(node.start),
            None if escaped(source, found) => bar_before(found),
            None => return found + 1,
        };
    }
    line_start
}

/// Stands for a byte of a closed node: no bracket, space or part of a name.
const MASK: char = '\u{1}';
/// The end of a closed node that no sigil may follow.
const WORD_MASK: char = 'x';

/// The source from `from` to `to` with the closed nodes in it masked. Every offset stays in place.
fn masked(source: &str, from: usize, to: usize, nodes: &[ClosedNode<'_>]) -> String {
    let mut text = String::with_capacity(to - from);
    let mut at = from;
    let mut previous_end = None;
    let mut bars = false;
    for node in nodes {
        text.push_str(source.get(at..node.start).unwrap_or(""));
        if previous_end != Some(node.start) {
            bars = bars_extension(source, node.start);
        }
        previous_end = Some(node.end);
        bars = match node.kind {
            "symbol" => char_before(source, node.end) == Some(':'),
            // A braced comment leaves what stands before it to decide.
            "comment" => bars,
            _ => false,
        };
        let hidden = node.end - at.max(node.start) - 1;
        text.extend(std::iter::repeat_n(MASK, hidden));
        text.push(if bars { WORD_MASK } else { MASK });
        at = node.end;
    }
    text.push_str(source.get(at..to).unwrap_or(""));
    text
}

fn char_before(text: &str, at: usize) -> Option<char> {
    text.get(..at)?.chars().next_back()
}

/// The character before `at` when no backslash escapes it.
fn mark_before(text: &str, at: usize) -> Option<char> {
    char_before(text, at).filter(|mark| !escaped(text, at - mark.len_utf8()))
}

/// C2-I-090, C2-I-129: whether the text before `at` ends in a character that no extension starts behind.
fn bars_extension(text: &str, at: usize) -> bool {
    char_before(text, at).is_some_and(is_word) || mark_before(text, at) == Some(':')
}

/// C2-I-094: whether `at` follows the name of an inline extension, whose bracket holds no label.
fn follows_extension_name(text: &str, at: usize) -> bool {
    let before = text.get(..at).unwrap_or("");
    let head = before.trim_end_matches(|c: char| u8::try_from(c).is_ok_and(name_char));
    let name = before.get(head.len()..).unwrap_or("").as_bytes();
    let named = match name {
        [only] => only.is_ascii_alphabetic(),
        [first, .., last] => {
            (first.is_ascii_alphabetic() || *first == b'_') && last.is_ascii_alphanumeric()
        }
        [] => false,
    };
    named
        && head.ends_with(':')
        && !escaped(text, head.len() - 1)
        && !bars_extension(text, head.len() - 1)
}

/// The offsets of the `]` that no backslash escapes.
fn closers(text: &str) -> impl DoubleEndedIterator<Item = usize> + '_ {
    text.match_indices(']')
        .map(|(at, _)| at)
        .filter(|&at| !escaped(text, at))
}

/// C2-I-023: the offsets of the `%%` from `from` on that stand behind whitespace.
fn comment_marks(text: &str, from: usize) -> impl DoubleEndedIterator<Item = usize> + '_ {
    let bytes = text.as_bytes().get(from..).unwrap_or(&[]);
    bytes
        .windows(2)
        .enumerate()
        .filter(|(_, pair)| *pair == b"%%")
        .map(move |(at, _)| from + at)
        .filter(|&at| char_before(text, at).is_some_and(is_flank_space))
}

/// C2-I-076, C2-I-077: where a label of the line ends. The offsets asked for only grow, so each
/// end is found once.
struct LabelEnds<'s> {
    source: &'s str,
    bracket: Option<usize>,
    comment: Option<usize>,
}

impl<'s> LabelEnds<'s> {
    const fn new(source: &'s str) -> Self {
        Self {
            source,
            bracket: None,
            comment: None,
        }
    }

    /// The `]` that closes a label opened at `at`, unless a line comment or the end of the line comes first.
    fn close(&mut self, at: usize) -> Option<usize> {
        let end = self.source.len();
        let stale = |found: Option<usize>| found.is_none_or(|found| found <= at);
        if stale(self.bracket) {
            let rest = self.source.get(at..).unwrap_or("");
            self.bracket = Some(closers(rest).next().map_or(end, |found| at + found));
        }
        if stale(self.comment) {
            self.comment = Some(comment_marks(self.source, at).next().unwrap_or(end));
        }
        self.bracket.filter(|&found| Some(found) < self.comment)
    }

    /// C2-I-087: `[^]` has no label, so its `[` is text.
    fn is_empty_footnote(&mut self, at: usize) -> bool {
        self.close(at)
            .and_then(|close| self.source.get(at + 2..close))
            .is_some_and(crate::chars::is_blank_line)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Bracket {
    /// The label of a full reference.
    Label,
    /// The label of a footnote reference.
    Footnote,
    InlineNote,
    /// The content of an inline extension.
    Extension,
    Pair,
    Text,
}

/// The bracket stack of a line.
#[derive(Default)]
struct OpenBrackets {
    open: Vec<Bracket>,
    notes: usize,
    /// The last `]` that closed an ordinary pair.
    pair_end: Option<usize>,
}

impl OpenBrackets {
    fn close(&mut self, at: usize) {
        match self.open.pop() {
            Some(Bracket::InlineNote) => self.notes -= 1,
            Some(Bracket::Pair) => self.pair_end = Some(at),
            _ => {}
        }
    }

    /// Opens the `[` at `at` and returns the last byte read: a complete footnote label is passed
    /// whole (C2-I-076), and the label of a full reference ends like a pair.
    fn take(&mut self, bracket: Bracket, ends: &mut LabelEnds<'_>, at: usize) -> usize {
        match bracket {
            Bracket::Text => return at,
            Bracket::Footnote => return ends.close(at).unwrap_or(at),
            Bracket::Label => self.open.push(Bracket::Pair),
            Bracket::InlineNote => {
                self.notes += 1;
                self.open.push(bracket);
            }
            Bracket::Extension | Bracket::Pair => self.open.push(bracket),
        }
        at
    }

    /// What the `[` at `at` opens where no `]` cuts a label short.
    fn kind(&self, text: &str, ends: &mut LabelEnds<'_>, at: usize) -> Bracket {
        if follows_extension_name(text, at) {
            return Bracket::Extension;
        }
        let before = mark_before(text, at);
        let next = text.as_bytes().get(at + 1);
        // C2-I-089: an inline footnote holds no footnote reference and no inline footnote.
        if self.notes == 0 {
            // `{^` opens a superscript.
            if before == Some('^') && mark_before(text, at - 1) != Some('{') {
                return Bracket::InlineNote;
            }
            if next == Some(&b'^') && before != Some('!') {
                return if ends.is_empty_footnote(at) {
                    Bracket::Text
                } else {
                    Bracket::Footnote
                };
            }
        }
        // C2-I-078: a label that starts with an at-sign or a caret is no reference label.
        if self.pair_end.is_some_and(|end| end + 1 == at) && !matches!(next, Some(b'@' | b'^')) {
            Bracket::Label
        } else {
            Bracket::Pair
        }
    }
}

/// Whether the line `source` ends inside the label of a full reference or of a footnote reference.
/// `text` is the line with its closed nodes masked.
fn leaves_label_open(source: &str, text: &str) -> bool {
    if first_label(text).is_none() {
        return false;
    }
    // A label ends at a `]` and fails at a line comment, also at one that reads as part of an atom here.
    let last_end = closers(source)
        .next_back()
        .max(comment_marks(source, 0).next_back());
    let mut ends = LabelEnds::new(source);
    let mut brackets = OpenBrackets::default();
    let mut blocks = BlockMemo::default();
    let mut at = 0;
    while let Some(mark) = text.as_bytes().get(at) {
        match mark {
            b'\\' => at += 1,
            b'{' => {
                if let Some((_, end)) = blocks.parse(source, at) {
                    at = end - 1;
                }
            }
            b']' => brackets.close(at),
            b'[' => {
                let bracket = brackets.kind(text, &mut ends, at);
                // C2-I-076: a label is taken whole up to the next `]` of the source, before any
                // atom in it is read.
                if matches!(bracket, Bracket::Label | Bracket::Footnote) && last_end < Some(at) {
                    return true;
                }
                at = brackets.take(bracket, &mut ends, at);
            }
            _ => {}
        }
        at += 1;
    }
    false
}
