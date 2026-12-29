//! The written text map, unheld openers and the line visits that escape them.

use super::super::node::{N, caption, children, has, id, is_break, is_inline_parent, span, text};
use super::super::raw_text;
use super::super::state::{PLACE_COLUMNS, Writer};
use super::across::interrupts_paragraph;
use super::opened_line::repair_opened_line;
use super::opener_shape::{has_opener_shape, is_pending, nested_opener};
use super::placed_lines::{lose_split_nodes, splits};
use super::resume::{resume_ended_leaf, resume_leaf_line};
use super::split_text::{lose_behind, lost_or_split};
use super::{
    Check, Chunk, closing_mark, compare_block, escape_at, escape_line_start, exhausted,
    missing_block, opener_offsets, opener_shift, reads_into_closer, refs, run_offset, text_at,
    written_newlines,
};
use crate::ast::NodeKind;
use crate::hash::{AddrMap, AddrSet};
use crate::view::{Arr, V};
use crate::write::grammar::{self, byte, ch};
use crate::write::node::kind;
use std::collections::HashMap;

/// A text of the tree as written in a paragraph: its node, the node holding it, and the byte range of its spelling
/// in the paragraph's content.
pub(super) struct WrittenText<'t> {
    node: N<'t>,
    owner: N<'t>,
    start: usize,
    end: usize,
}

/// Where the tree's inline nodes stand in the written content of a paragraph.
#[derive(Default)]
pub(super) struct WrittenMap<'t> {
    texts: Vec<WrittenText<'t>>,
    /// The type and content offset of each other inline node.
    held: AddrSet<(NodeKind, usize)>,
    /// The content span of each mapped node, by id.
    spans: AddrMap<usize, (usize, usize)>,
    /// Where the last `value_offset` walk stopped: text index, spelled and value offset. Openers come in source
    /// order, so the next walk in the same text resumes there instead of from its start.
    walked: std::cell::Cell<Option<(usize, usize, usize)>>,
}

/// Nesting past this depth is not mapped.
pub(super) const MAP_DEPTH: usize = 64;

mod children;
mod lines;
mod spellings;
use super::super::inline::AT_PAIRED_END;
use children::content_spelling_flags;
pub(super) use children::written_children;
use lines::{content_lines, to_content};
#[cfg(test)]
pub(super) use spellings::map_written;
use spellings::{end_spellings, find_spelled, record_spellings};

fn map_level<'t>(
    w: &mut Writer<'t>,
    owner: N<'t>,
    nodes: &[N<'t>],
    content: &str,
    (from, to): (usize, usize),
    (flags, depth): (u32, usize),
    out: &mut WrittenMap<'t>,
) {
    let mut at = from;
    for &n in nodes {
        // The end of a pair reaches the nodes of its own list alone, so a deeper level is recorded without it.
        let recorded = w.inline_spellings.as_mut().and_then(|s| {
            s.remove(&(id(n), flags))
                .or_else(|| s.remove(&(id(n), flags & !AT_PAIRED_END)))
        });
        let spelled = if let Some(spelled) = recorded {
            spelled
        } else {
            super::super::inline::write_inline(w, n, flags)
        };
        if spelled.is_empty() {
            continue;
        }
        let Some(start) = find_spelled(content, (at, to), &spelled) else {
            return;
        };
        let end = start + spelled.len();
        at = end;
        out.spans.insert(id(n), (start, end));
        match kind(n) {
            NodeKind::Text => out.texts.push(WrittenText {
                node: n,
                owner,
                start,
                end,
            }),
            NodeKind::SoftBreak | NodeKind::HardBreak => {}
            t => {
                out.held.insert((t, start));
                if depth < MAP_DEPTH && is_inline_parent(n) {
                    let kids = refs(children(n));
                    let flags = content_spelling_flags(n, flags);
                    map_level(w, n, &kids, content, (start, end), (flags, depth + 1), out);
                }
            }
        }
    }
}

/// The byte of the value of text `k` of `map` that its spelling holds at content offset `at`, where it is one; a
/// backslash the writer added is none.
fn value_offset(map: &WrittenMap<'_>, content: &str, k: usize, at: usize) -> Option<usize> {
    let t = map.texts.get(k)?;
    let value = text(t.node).as_bytes();
    let spelled = content.as_bytes().get(t.start..t.end)?;
    let (mut si, mut vi) = match map.walked.get() {
        Some((walked, si, vi)) if walked == k && t.start + si <= at => (si, vi),
        _ => (0, 0),
    };
    while si < spelled.len() && vi < value.len() {
        if spelled.get(si) == value.get(vi) {
            if t.start + si == at {
                map.walked.set(Some((k, si, vi)));
                return Some(vi);
            }
            vi += 1;
        }
        si += 1;
    }
    None
}

/// Reports the openers `unheld` of an earlier comparison of the same round in `c`.
pub(super) fn report_unheld<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    e: N<'t>,
    kids: &[N<'t>],
    a: V<'_>,
) {
    let (Some(source), Some((start, _))) = (c.source.clone(), span(a)) else {
        return;
    };
    // The write of the content records the spellings the map takes, so no node is written twice.
    let saved = record_spellings(w, kids, 0);
    let content = super::super::inline::write_content(w, kids, c.flags);
    let lines = content_lines(&source, start, &content).or_else(|| {
        // An attribute line can hide an unheld code span. In that case the
        // first parsed inline locates the content line behind the attribute.
        if !c.inline_context.unheld_code {
            return None;
        }
        let first = children(a).first().and_then(span).map_or(start, |(s, _)| s);
        content_lines(&source, first, &content)
    });
    let mut map = WrittenMap::default();
    if lines.is_some() {
        map_level(
            w,
            e,
            kids,
            &content,
            (0, content.len()),
            (c.flags, 0),
            &mut map,
        );
    }
    end_spellings(w, saved);
    let Some(lines) = lines else {
        return;
    };
    let mut pending: Vec<V<'_>> = children(a).iter().collect();
    pending.reverse();
    while let Some(node) = pending.pop() {
        pending.extend(children(node).iter().collect::<Vec<_>>().into_iter().rev());
        if let Some((x, offset)) = unheld_opener(&map, &lines, &content, node, 0)
            && !reads_into_closer(x.owner, x.node, offset)
            && (escape_at(w, c, x.node, offset)
                || c.bare_rows.contains(&(id(x.node), offset))
                || c.rowless_trials.remove(&(id(x.node), offset)))
        {
            // C2-W-088: another case backslash does not cancel a reported kind.
            c.closers.remove(&(id(x.node), offset));
            c.constructs.push((x.node, offset));
            c.unheld.push((x.node, offset));
        }
    }
}

/// The tree text and value offset of the opener of the parse node `node`, where it opens at or behind `behind` on a
/// text the round wrote and the tree holds no node of its type there.
pub(super) fn unheld_opener<'m, 't>(
    map: &'m WrittenMap<'t>,
    lines: &[(usize, usize)],
    content: &str,
    node: V<'_>,
    behind: usize,
) -> Option<(&'m WrittenText<'t>, usize)> {
    let t = kind(node);
    if matches!(t, NodeKind::Text | NodeKind::SoftBreak) {
        return None;
    }
    let at = span(node)
        .and_then(|(s, _)| to_content(lines, content, s))
        .filter(|&at| at >= behind && !map.held.contains(&(t, at)))?;
    let owner_of = |at: usize| {
        let k = map
            .texts
            .partition_point(|x| x.start <= at)
            .checked_sub(1)?;
        let x = map.texts.get(k).filter(|x| at < x.end)?;
        Some((x, value_offset(map, content, k, at)?))
    };
    let shift = opener_shift(node);
    owner_of(at + shift).or_else(|| {
        // C2-W-090: the shifted target may belong to a tree dash.
        if shift == 0 {
            return None;
        }
        owner_of(at + grammar::prefix_offset(node))
    })
}

/// The blocks of a parse by the line they start on, from the first line of the group.
#[derive(Default)]
pub(super) struct Starts {
    /// The place of each paragraph.
    paragraphs: AddrSet<usize>,
    /// The lines on which a block other than a paragraph starts.
    lines: AddrSet<i64>,
    /// The columns at which a block other than a paragraph or a table cell starts, by line.
    columns: HashMap<i64, Vec<usize>>,
    first_div_line: Option<i64>,
    /// The paragraphs of the parse, by the line they start on.
    paragraph_lines: HashMap<i64, ParagraphStart>,
    /// The lines a text of the parse starts with a brace.
    brace_lines: AddrSet<i64>,
    /// The lines that start a line of a line block, which opened on an earlier line.
    line_block_lines: AddrSet<i64>,
    /// C2-W-016: the lines behind the marker of a lone CR in the paragraph that reads it as text. The markers there are
    /// text too, so no escape behind them can change what the parse has.
    marker_text_lines: AddrSet<i64>,
}

/// Where a paragraph of the parse starts.
struct ParagraphStart {
    /// The line its container starts on, -1 for the document.
    container: i64,
    /// The line it ends on.
    end: i64,
    column: usize,
    /// The text it reads first, where that is a brace-led text of a paragraph without attributes.
    brace_text: Option<String>,
}

impl Starts {
    pub(super) fn read(&mut self, node: V<'_>, offset: i64) {
        self.read_below(node, offset, -1, false);
    }

    /// `in_cell`: C2-W-088, a row has the line kind `|`; the blocks of its cells open nothing of their own.
    fn read_below(&mut self, node: V<'_>, offset: i64, container: i64, in_cell: bool) {
        for block in children(node) {
            let in_cell = in_cell || kind(block) == NodeKind::TableCell;
            if let (Some(line), Some(col)) = (
                super::super::node::pos_field(block, "startLine"),
                super::super::node::pos_field(block, "startColumn"),
            ) {
                self.read_block(block, line - offset, col, container, in_cell);
            }
            if !is_inline_parent(block) {
                let inner =
                    super::super::node::pos_field(block, "startLine").map_or(-1, |l| l - offset);
                self.read_below(block, offset, inner, in_cell);
            }
            if let Some(cap) = caption(block) {
                let inner =
                    super::super::node::pos_field(cap, "startLine").map_or(-1, |l| l - offset);
                self.read_below(cap, offset, inner, in_cell);
            }
        }
    }

    fn read_block(&mut self, block: V<'_>, line: i64, col: i64, container: i64, in_cell: bool) {
        if kind(block) == NodeKind::Line {
            self.line_block_lines.insert(line);
            return;
        }
        // A paragraph created under a div can begin at an attachment marker
        // after earlier fence repairs. That marker still needs its own
        // line escape when the surrounding div is rewritten (CC-1565).
        let attached_paragraph = kind(block) == NodeKind::Paragraph
            && self.first_div_line.is_some()
            && children(block).first().is_some_and(|n| {
                kind(n) == NodeKind::Text && text(n).trim_end_matches([' ', '\t']) == "+"
            });
        if kind(block) != NodeKind::Paragraph || attached_paragraph {
            self.lines.insert(line);
        }
        if !in_cell
            && kind(block) != NodeKind::Paragraph
            && let Ok(column) = usize::try_from(col - 1)
        {
            self.columns.entry(line).or_default().push(column);
        }
        if kind(block) == NodeKind::Div {
            self.first_div_line = Some(self.first_div_line.map_or(line, |first| first.min(line)));
        }
        if kind(block) == NodeKind::Paragraph
            && let (Ok(l), Ok(cc)) = (usize::try_from(line), usize::try_from(col - 1))
        {
            self.paragraphs.insert(l * PLACE_COLUMNS + cc);
            let offset =
                super::super::node::pos_field(block, "startLine").map_or(0, |raw| raw - line);
            self.read_brace_lines(block, offset);
            let brace_text = children(block)
                .first()
                .filter(|n| {
                    !has(block, "attrs")
                        && kind(*n) == NodeKind::Text
                        && text(*n).starts_with(ch::LBRACE)
                })
                .map(|n| text(n).to_owned());
            self.paragraph_lines.insert(
                line,
                ParagraphStart {
                    container,
                    end: super::super::node::pos_field(block, "endLine")
                        .map_or(line, |end| end - offset),
                    column: cc,
                    brace_text,
                },
            );
        }
    }

    /// Finds the [`Self::marker_text_lines`] of the paragraphs `written` at their places.
    fn read_marker_text(&mut self, written: &[(N<'_>, usize)]) {
        let mut empty: Vec<usize> = written
            .iter()
            .filter(|(node, place)| place % PLACE_COLUMNS > 0 && disappears_at_lf(*node))
            .map(|(_, place)| *place)
            .collect();
        if empty.is_empty() || written.iter().any(|(node, _)| holds_cr_text(*node)) {
            return;
        }
        empty.sort_unstable();
        for (&start, paragraph) in &self.paragraph_lines {
            // A paragraph that starts at the place itself, or behind it, holds no marker in front of it.
            let Ok(first) = usize::try_from(start) else {
                continue;
            };
            let after = first * PLACE_COLUMNS + paragraph.column;
            let next = empty.partition_point(|place| *place <= after);
            if let Some(place) = empty.get(next) {
                let line = i64::try_from(place / PLACE_COLUMNS).unwrap_or(i64::MAX - 1);
                self.marker_text_lines.extend(line + 1..=paragraph.end);
            }
        }
    }

    /// The lines of `paragraph` whose first inline is a text led by a brace.
    fn read_brace_lines(&mut self, paragraph: V<'_>, offset: i64) {
        let mut line_start = true;
        for n in children(paragraph) {
            if line_start
                && kind(n) == NodeKind::Text
                && text(n).starts_with(ch::LBRACE)
                && let Some(line) = super::super::node::pos_field(n, "startLine")
            {
                self.brace_lines.insert(line - offset);
            }
            line_start = is_break(Some(n));
        }
    }

    /// C2-W-088: a paragraph line in a container that starts below the paragraph's first line is a line of that
    /// container and reports its line kind. A bracket there opens nothing (C2-B-081), and a brace-led leaf that the
    /// parse still reads as the same text claims nothing (C2-I-035).
    fn opens_in_later_container(
        &self,
        w: &Writer<'_>,
        line: i64,
        first: i64,
        leaf: Option<N<'_>>,
    ) -> bool {
        let Some(start) = self.paragraph_lines.get(&line) else {
            return false;
        };
        let same_text = start.brace_text.as_deref().is_some_and(|parsed| {
            leaf.is_some_and(|n| kind(n) == NodeKind::Text && text(n) == parsed)
        });
        // Every later `:::` line of the paragraph takes its escape in this round (`later_div_fence`), so a line below
        // the first div is a line of the div such a fence opens.
        let below_div = self
            .first_div_line
            .is_some_and(|div| div > first && line > div);
        (start.container > first || below_div)
            && !same_text
            && usize::try_from(line)
                .ok()
                .and_then(|l| w.lines.get(l))
                .and_then(|written| written.chars().nth(start.column))
                != Some(ch::LBRACKET)
    }
}

/// The text of the run of text nodes starting at `nodes[from]`: one source line may be split over several.
pub(super) fn run_text<'a>(nodes: &[V<'a>], from: usize) -> std::borrow::Cow<'a, str> {
    let Some(first) = text_at(nodes, from) else {
        return "".into();
    };
    if text_at(nodes, from + 1).is_none() {
        return text(first).into();
    }
    let mut k = from;
    let mut joined = String::new();
    while let Some(n) = text_at(nodes, k) {
        joined.push_str(text(n));
        k += 1;
    }
    joined.into()
}

/// Escapes the block opener of the text run at `nodes[from]`, best offset first (C2-W-090, C2-W-092).
pub(super) fn escape_run_opener<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    nodes: &[N<'t>],
    from: usize,
) -> bool {
    escape_run_opener_at(w, c, nodes, from).is_some()
}

/// [`escape_run_opener`], giving the offset in the run that took the backslash.
pub(super) fn escape_run_opener_at<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    nodes: &[N<'t>],
    from: usize,
) -> Option<usize> {
    opener_offsets(&run_text(nodes, from))
        .into_iter()
        .find(|&at| run_offset(nodes, from, at).is_some_and(|(n, k)| escape_at(w, c, n, k)))
}

/// C2-W-088: "A block opener behind the marker of another block on the same line ... take[s] its own escape and
/// give[s] no kind." Each block the parse of the line starts behind `mark` takes a backslash at the character
/// C2-W-090 escapes: the delimiter of an alphanumeric marker, the second hyphen of a hyphen run.
pub(super) fn escape_nested_openers<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    nodes: &[N<'t>],
    from: usize,
    mark: usize,
) {
    if exhausted(w) {
        return;
    }
    let run = run_text(nodes, from);
    let line = run.split('\n').next().unwrap_or("");
    if line.len() <= mark + 1 {
        return;
    }
    let mut source = line.to_string();
    if line.len() == run.len() {
        let mut k = from;
        while text_at(nodes, k).is_some() {
            k += 1;
        }
        rest_of_line(nodes.get(k..).unwrap_or(&[]), &mut source);
    }
    source.push('\n');
    // A description marker opens its block only behind a term, as in the document the bare parse read.
    let context = if line.as_bytes().get(mark) == Some(&byte::DESCRIPTION) {
        grammar::TERM_CONTEXT
    } else {
        ""
    };
    let chunk = Chunk::new(format!("{context}{source}"));
    let mut starts = Vec::new();
    block_starts(chunk.read(w, None), context.len() + line.len(), &mut starts);
    let b = line.as_bytes();
    for start in starts {
        let Some(start) = start.checked_sub(context.len()) else {
            continue;
        };
        if start <= mark {
            continue;
        }
        let mut at = start;
        if b.get(at).is_some_and(|&b| grammar::ORDERED_PREFIX.has(b)) {
            while b.get(at).is_some_and(|x| !x.is_ascii_punctuation()) {
                at += 1;
            }
        } else if line
            .get(at..)
            .is_some_and(|r| r.starts_with(grammar::HYPHEN_RUN))
        {
            at += grammar::HYPHEN_OFFSET;
        }
        if let Some((n, k)) = run_offset(nodes, from, at)
            && escape_at(w, c, n, k)
        {
            c.own_escapes.insert((id(n), k));
        }
    }
}

#[path = "nested_line.rs"]
mod nested_line;
use nested_line::rest_of_line;

/// The offsets below `len` where a block of `node` other than a paragraph starts.
pub(super) fn block_starts(node: V<'_>, len: usize, starts: &mut Vec<usize>) {
    for block in children(node) {
        let Some((start, _)) = span(block).filter(|&(start, _)| start < len) else {
            continue;
        };
        if kind(block) != NodeKind::Paragraph {
            starts.push(start);
        }
        // C2-W-088: a row has the line kind `|`; its cells open no block of their own.
        if !is_inline_parent(block) && kind(block) != NodeKind::Table {
            block_starts(block, len, starts);
        }
    }
}

/// The line visit of one paragraph written at a place of the group.
struct OpenerLines<'s> {
    starts: &'s Starts,
    line: i64,
    first_line: i64,
    first_column: usize,
}

impl OpenerLines<'_> {
    /// C2-W-088: a block that opens behind another block's marker on the line of `node` takes its own escape.
    fn nested<'t>(&self, w: &Writer<'t>, c: &mut Check<'t>, node: Option<N<'t>>) {
        let Some(node) = node.filter(|n| kind(*n) == NodeKind::Text) else {
            return;
        };
        let Some(columns) = self.starts.columns.get(&self.line) else {
            return;
        };
        let written = usize::try_from(self.line)
            .ok()
            .and_then(|l| w.lines.get(l))
            .map_or("", String::as_str);
        let value = text(node);
        // The text stands behind the prefix of its line, which can hold the same characters, as the markers of `- - -`.
        let from = if self.line == self.first_line {
            self.first_column
        } else {
            0
        };
        let Some(start) = written
            .get(from..)
            .and_then(|rest| rest.find(value))
            .map(|k| k + from)
            .or_else(|| written.find(value))
        else {
            return;
        };
        for &column in columns {
            let Some(byte) = written.char_indices().nth(column).map(|(k, _)| k) else {
                continue;
            };
            let Some(at) = byte.checked_sub(start).map(|k| nested_opener(value, k)) else {
                continue;
            };
            if at < value.len() && escape_at(w, c, node, at) {
                c.own_escapes.insert((id(node), at));
            }
        }
    }

    /// C2-W-088: a line-start brace that the parse still reads as text reports no kind.
    fn held_brace(&self, c: &mut Check<'_>, node: Option<N<'_>>) {
        if let Some(node) =
            node.filter(|n| kind(*n) == NodeKind::Text && text(*n).starts_with(ch::LBRACE))
            && self.starts.brace_lines.contains(&self.line)
        {
            c.text_braces.insert((id(node), 0));
        }
    }

    /// C2-W-092: a line of a line block has no opener of its own; it is one only where it would interrupt the
    /// paragraph the tree holds, as a fence run or a table row does, and a list marker at the top level does not.
    fn interrupts_as_line<'t>(
        &self,
        w: &mut Writer<'t>,
        c: &Check<'t>,
        nodes: &[N<'t>],
        from: usize,
    ) -> bool {
        self.starts.line_block_lines.contains(&self.line)
            && has_opener_shape(nodes, from)
            && interrupts_paragraph(w, c, nodes, from)
    }

    fn visit<'t>(&mut self, w: &mut Writer<'t>, c: &mut Check<'t>, nodes: &[N<'t>], owner: N<'t>) {
        for (at, &node) in nodes.iter().enumerate() {
            if has(node, "children") {
                self.visit(w, c, &refs(children(node)), owner);
                continue;
            }
            let prior = nodes.get(..at).and_then(|prefix| prefix.last()).copied();
            self.advance_leaf_line(w, c, node, prior);
            if !is_break(Some(node)) {
                continue;
            }
            let later_div_fence = self
                .starts
                .first_div_line
                .is_some_and(|first| self.line >= first)
                && nodes.get(at + 1).is_some_and(|n| {
                    kind(*n) == NodeKind::Text && text(*n).starts_with(grammar::DIV_FENCE.prefix)
                });
            if (self.starts.lines.contains(&self.line)
                || later_div_fence
                || self.starts.opens_in_later_container(
                    w,
                    self.line,
                    self.first_line,
                    nodes.get(at + 1).copied(),
                )
                || self.interrupts_as_line(w, c, nodes, at + 1))
                && has_opener_shape(nodes, at + 1)
                && !is_pending(c, nodes, at + 1)
            {
                escape_line_start(w, c, nodes, at + 1, owner);
            }
            self.nested(w, c, nodes.get(at + 1).copied());
            self.held_brace(c, nodes.get(at + 1).copied());
        }
    }

    fn advance_leaf_line<'t>(
        &mut self,
        w: &mut Writer<'t>,
        c: &Check<'_>,
        node: N<'t>,
        prior: Option<N<'t>>,
    ) {
        let newlines = written_newlines(w, c.flags, node);
        // The cell writer removes a text's first newline after a break.
        let dropped = c.flags & super::super::inline::IN_CELL != 0
            && kind(node) == NodeKind::Text
            && text(node).starts_with('\n')
            && is_break(prior);
        self.line += i64::try_from(newlines - usize::from(dropped)).unwrap_or(0);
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

pub(super) fn escape_opener_lines<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    e: N<'t>,
    place: usize,
    starts: &Starts,
) {
    let top = refs(children(e));
    let line = i64::try_from(place / PLACE_COLUMNS).unwrap_or(0);
    let holds_text = || {
        starts.marker_text_lines.contains(&line)
            && !disappears_at_lf(e)
            && !opens_behind_marker(w, place)
    };
    if !starts.paragraphs.contains(&place)
        && has_opener_shape(&top, 0)
        && !is_pending(c, &top, 0)
        && !holds_text()
    {
        escape_line_start(w, c, &top, 0, e);
    }
    let mut lines = OpenerLines {
        starts,
        line,
        first_line: line,
        first_column: place % PLACE_COLUMNS,
    };
    lines.nested(w, c, top.first().copied());
    lines.held_brace(c, top.first().copied());
    lines.visit(w, c, &top, e);
}

/// After a block read back as another block, finds the other lines of the group that opened a block (C2-W-092).
pub fn escape_openers<'t>(w: &mut Writer<'t>, c: &mut Check<'t>, parsed: V<'_>, offset: i64) {
    if !c.misaligned {
        return;
    }
    let mut starts = Starts::default();
    starts.read(parsed, offset);
    starts.read_marker_text(&w.starts);
    for &(node, place) in &w.starts.clone() {
        if !has(node, "attrs") && !has(node, "lang") {
            escape_opener_lines(w, c, node, place, &starts);
        }
    }
}

/// A paragraph made solely of a CR joins the line ending (C2-W-016).
/// Its successor still owns the next actual block.
pub(super) fn disappears_at_lf(node: V<'_>) -> bool {
    if kind(node) != NodeKind::Paragraph {
        return false;
    }
    let kids = children(node);
    kids.len() == 1
        && kids
            .first()
            .is_some_and(|n| kind(n) == NodeKind::Text && text(n) == "\r")
}

/// Whether the paragraph `node` holds a CR beside other text, which can move the lines of its group.
fn holds_cr_text(node: V<'_>) -> bool {
    kind(node) == NodeKind::Paragraph
        && !disappears_at_lf(node)
        && (children(node).iter())
            .any(|kid| kind(kid) == NodeKind::Text && text(kid).contains('\r'))
}

/// Compares `es` where they do not read back in their own blocks. False where they do.
fn compare_unlike<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    es: Arr<'t>,
    as_: Arr<'_>,
    owner: N<'t>,
) -> bool {
    super::broken_lines::compare(w, c, es, as_, owner) || super::read_blocks::compare(w, c, es, as_)
}

/// Compares the blocks `es` of `owner`, as they were written, with their parse `as_`.
pub fn compare_blocks<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    es: Arr<'t>,
    as_: Arr<'_>,
    owner: N<'t>,
) {
    let forms = c.forms.len();
    let losses = c.losses.len();
    if !compare_unlike(w, c, es, as_, owner) {
        compare_aligned(w, c, es, as_, owner);
    }
    let is_split = c.losses.len() > losses && es.iter().any(splits);
    if is_split {
        lose_split_nodes(c, es, losses);
    }
    c.text_only += usize::from(is_split);
    super::placed_lines::compare(w, c, es, as_, (forms, is_split));
}

fn compare_aligned<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    es: Arr<'t>,
    as_: Arr<'_>,
    owner: N<'t>,
) {
    let before = c.changes();
    let mut at = 0;
    let mut skipped = 0;
    let mut further = 0;
    let mut aligned = 0;
    let is_written = super::super::table::written_entries(owner);
    for (index, e) in es.iter().enumerate() {
        if index < aligned {
            continue;
        }
        if !is_written(e) {
            skipped += 1;
            continue;
        }
        let Some(a) = as_.get(at) else { break };
        let losses = c.losses.len();
        if es.len() > as_.len() + skipped && disappears_at_lf(e) {
            missing_block(w, c, e);
            skipped += 1;
            continue;
        }
        if !compare_block(w, c, e, a) {
            if kind(a) != NodeKind::Paragraph {
                repair_opened_line(w, c, &refs(children(e)), e, Some(a), None);
            }
            return resume_leaf_line(w, c, e, as_, at);
        }
        let split = lose_behind(w, c, e, as_.from(at), losses);
        resume_ended_leaf(w, c, e, as_, at);
        further += split;
        at += 1 + split + raw_text::further_paragraphs(e);
        if c.losses.len() > losses && splits(e) {
            // The parse holds an unknown count of parts, so the blocks behind the last split one align at its end.
            let mut splitting = es.iter().enumerate().filter(|(_, e)| splits(*e));
            aligned = splitting.next_back().map_or(aligned, |(last, _)| last + 1);
            at = at.max(as_.len().saturating_sub(es.len() - aligned));
        }
    }
    if es.len() + further == as_.len() + skipped
        || c.changes() > before
        || es.iter().any(|e| lost_or_split(w, e))
    {
        return;
    }
    c.misaligned = true;
    lose_unaligned(w, c, es, as_, (owner, skipped));
}

/// Reports what the blocks `es` of `owner` and their parse `as_` do not both hold, `skipped` blocks aside.
fn lose_unaligned<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    es: Arr<'t>,
    as_: Arr<'_>,
    (owner, skipped): (N<'t>, usize),
) {
    let missing = es.get(as_.len() + skipped);
    if let (true, Some(m)) = (kind(owner) == NodeKind::LineBlock, missing) {
        escape_line_start(w, c, &refs(children(m)), 0, m);
    } else if let (true, Some(m)) = (es.len() > as_.len(), missing) {
        missing_block(w, c, m);
    } else if kind(owner) == NodeKind::ListItem
        && as_
            .iter()
            .skip(es.len())
            .all(|n| kind(n) == NodeKind::Comment)
    {
        // A trailing comment that moved into this item is lost at its
        // original slot. The existing item and its blocks still match.
    } else {
        c.losses.push((owner, None));
    }
}
