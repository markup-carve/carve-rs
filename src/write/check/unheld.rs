//! The written text map, unheld openers and the line visits that escape them.

use super::super::node::{N, caption, children, has, id, is_break, is_inline_parent, span, text};
use super::super::state::{PLACE_COLUMNS, Writer};
use super::across::interrupts_paragraph;
use super::opened_line::repair_opened_line;
use super::opener_shape::{has_opener_shape, is_pending, nested_opener};
use super::resume::{resume_ended_leaf, resume_leaf_line};
use super::{
    Check, Chunk, closing_mark, compare_block, escape_at, escape_line_start, exhausted,
    missing_block, opener_offsets, opener_shift, reads_into_closer, refs, run_offset, text_at,
};
use crate::ast::NodeKind;
use crate::hash::AddrSet;
use crate::view::{Arr, V};
use crate::write::node::kind;
use std::collections::{HashMap, HashSet};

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
    held: HashSet<(NodeKind, usize)>,
    /// The content span of each mapped node, by id.
    spans: HashMap<usize, (usize, usize)>,
    /// Where the last `value_offset` walk stopped: text index, spelled and value offset. Openers come in source
    /// order, so the next walk in the same text resumes there instead of from its start.
    walked: std::cell::Cell<Option<(usize, usize, usize)>>,
}

/// Nesting past this depth is not mapped.
pub(super) const MAP_DEPTH: usize = 64;

mod spellings;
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
        let recorded = w
            .inline_spellings
            .as_mut()
            .and_then(|s| s.remove(&(id(n), flags)));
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
                    let flags = pair_flags(n, flags);
                    map_level(w, n, &kids, content, (start, end), (flags, depth + 1), out);
                }
            }
        }
    }
}

/// C2-W-069, C2-W-070: an emphasis or strong inside a pair of its kind is braced, so its content is written with
/// that pair's flags.
fn pair_flags(n: N<'_>, flags: u32) -> u32 {
    use super::super::inline::{AT_PAIRED_END, IN_EMPHASIS, IN_STRONG};
    match kind(n) {
        NodeKind::Emphasis => (flags & !AT_PAIRED_END) | IN_EMPHASIS | AT_PAIRED_END,
        NodeKind::Strong => (flags & !AT_PAIRED_END) | IN_STRONG | AT_PAIRED_END,
        _ => flags,
    }
}

/// C2-B-024: the line comments that end a line of a line block are written as lazy lines below its content.
fn written_children(e: N<'_>) -> Vec<N<'_>> {
    let mut kids = refs(children(e));
    if kind(e) == NodeKind::Line {
        while kids.len() > 1
            && kids.last().is_some_and(|n| {
                kind(*n) == NodeKind::Comment && super::super::node::s(*n, "form") == Some("line")
            })
        {
            kids.pop();
        }
    }
    kids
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
pub(super) fn report_unheld<'t>(w: &mut Writer<'t>, c: &mut Check<'t>, e: N<'t>, a: V<'_>) {
    let (Some(source), Some((start, _))) = (c.source.clone(), span(a)) else {
        return;
    };
    let kids = written_children(e);
    // The write of the content records the spellings the map takes, so no node is written twice.
    let saved = record_spellings(w, &kids, 0);
    let content = super::super::inline::write_content(w, &kids, c.flags);
    let lines = content_lines(&source, start, &content);
    let mut map = WrittenMap::default();
    if lines.is_some() {
        map_level(
            w,
            e,
            &kids,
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
            && (escape_at(w, c, x.node, offset) || c.bare_rows.contains(&(id(x.node), offset)))
        {
            // C2-W-088: another case backslash does not cancel a reported kind.
            c.closers.remove(&(id(x.node), offset));
            c.constructs.push((x.node, offset));
            c.unheld.push((x.node, offset));
            // C2-I-118: a bracket construct the tree does not hold may open on the last bracket a capped reader
            // pushed and run past this text.
            if text(x.node).as_bytes().get(offset) == Some(&b'[') {
                c.capped.push((x.node, offset, text(x.node).len()));
            }
        }
    }
}

/// Each line of the written `content` of a paragraph behind the prefix its line of `source` holds, from the
/// paragraph's `start`: (content offset, source offset). `None` where a line is not there.
pub(super) fn content_lines(
    source: &str,
    start: usize,
    content: &str,
) -> Option<Vec<(usize, usize)>> {
    let mut lines = Vec::new();
    let mut line_start = source
        .get(..start)
        .and_then(|b| b.rfind('\n'))
        .map_or(0, |p| p + 1);
    let mut content_at = 0;
    for part in content.split('\n') {
        let line_end = source
            .get(line_start..)
            .and_then(|r| r.find('\n'))
            .map_or(source.len(), |p| p + line_start);
        let line = source.get(line_start..line_end)?;
        let part_start = if line.ends_with(part) {
            line_end - part.len()
        } else {
            // A table cell's content stops before the rest of its row.
            let from = line_start.max(start);
            if content_at != 0 || from > line_end {
                return None;
            }
            from + source.get(from..line_end)?.find(part)?
        };
        lines.push((content_at, part_start));
        content_at += part.len() + 1;
        line_start = line_end + 1;
    }
    Some(lines)
}

/// The content offset of source offset `at`, where a line of [`content_lines`] holds it.
pub(super) fn to_content(lines: &[(usize, usize)], content: &str, at: usize) -> Option<usize> {
    let k = lines.partition_point(|&(_, s)| s <= at).checked_sub(1)?;
    let &(c_at, s_at) = lines.get(k)?;
    let next = lines
        .get(k + 1)
        .map_or(content.len(), |&(n, _)| n.saturating_sub(1));
    let off = c_at + (at - s_at);
    (off < next.max(c_at + 1)).then_some(off)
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
    owner_of(at + shift).or_else(|| (shift > 0).then(|| owner_of(at)).flatten())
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
}

/// Where a paragraph of the parse starts.
struct ParagraphStart {
    /// The line its container starts on, -1 for the document.
    container: i64,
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
                    !has(block, "attrs") && kind(*n) == NodeKind::Text && text(*n).starts_with('{')
                })
                .map(|n| text(n).to_owned());
            self.paragraph_lines.insert(
                line,
                ParagraphStart {
                    container,
                    column: cc,
                    brace_text,
                },
            );
        }
    }

    /// The lines of `paragraph` whose first inline is a text led by a brace.
    fn read_brace_lines(&mut self, paragraph: V<'_>, offset: i64) {
        let mut line_start = true;
        for n in children(paragraph) {
            if line_start
                && kind(n) == NodeKind::Text
                && text(n).starts_with('{')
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
                != Some('[')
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
    let context = if line.as_bytes().get(mark) == Some(&b':') {
        ":: x\n"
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
        if b.get(at).is_some_and(u8::is_ascii_alphanumeric) {
            while b.get(at).is_some_and(|x| !x.is_ascii_punctuation()) {
                at += 1;
            }
        } else if line.get(at..).is_some_and(|r| r.starts_with("--")) {
            at += 1;
        }
        if let Some((n, k)) = run_offset(nodes, from, at)
            && escape_at(w, c, n, k)
        {
            c.own_escapes.insert((id(n), k));
        }
    }
}

/// The rest of a line behind its first text run, as far as the line test needs it (C2-B-118, C2-B-166): a verbatim
/// node by its spelling, a paired span by its mark and text, another node by a letter. A node it cannot tell ends the
/// rest with a letter.
pub(super) fn rest_of_line(nodes: &[N<'_>], out: &mut String) {
    for &n in nodes {
        if is_break(Some(n)) {
            return;
        }
        if kind(n) == NodeKind::Text {
            match text(n).split_once('\n') {
                Some((head, _)) => return out.push_str(head),
                None => out.push_str(text(n)),
            }
            continue;
        }
        if !spell_on_line(n, out) {
            out.push('x');
            return;
        }
    }
}

/// Attributes follow a node, so they cannot make a fence behind it valid; they are left out.
pub(super) fn spell_on_line(n: N<'_>, out: &mut String) -> bool {
    let code = || {
        n.get("value")
            .and_then(V::as_str)
            .map(super::super::inline::code_span)
    };
    match kind(n) {
        NodeKind::Code => code().is_some_and(|c| {
            out.push_str(&c);
            true
        }),
        NodeKind::Math => code().is_some_and(|c| {
            out.push_str(if super::super::node::flag(n, "display") {
                "$$"
            } else {
                "$"
            });
            out.push_str(&c);
            true
        }),
        NodeKind::LiteralInline => code().is_some_and(|c| {
            out.push('!');
            out.push_str(&c);
            true
        }),
        t if t != NodeKind::Link
            && t != NodeKind::Span
            && closing_mark(t).is_some_and(|m| m != b']') =>
        {
            let Some(m) = closing_mark(t) else {
                return false;
            };
            out.push(char::from(m));
            let start = out.len();
            if !span_text(n, out) {
                out.truncate(start);
                return false;
            }
            if let Some(head) = out.get(start..).and_then(|inner| inner.find('\n')) {
                out.truncate(start + head);
                return true;
            }
            out.push('x');
            true
        }
        _ => {
            !holds_tick(n) && {
                out.push('x');
                true
            }
        }
    }
}

/// The text a paired span holds, a break as a line feed and other markup as `x`; false where a verbatim node or a
/// node holding a backtick stands in it.
pub(super) fn span_text(n: N<'_>, out: &mut String) -> bool {
    for &child in &refs(children(n)) {
        match kind(child) {
            NodeKind::Text => out.push_str(text(child)),
            NodeKind::SoftBreak | NodeKind::HardBreak => out.push('\n'),
            NodeKind::Code | NodeKind::Math | NodeKind::LiteralInline | NodeKind::RawInline => {
                return false;
            }
            _ if has(child, "children") => {
                if !span_text(child, out) {
                    return false;
                }
            }
            _ if holds_tick(child) => return false,
            _ => out.push('x'),
        }
    }
    true
}

pub(super) fn holds_tick(n: N<'_>) -> bool {
    let mut tick = false;
    n.each(&mut |_, v| {
        tick = tick || v.as_str().is_some_and(|s| s.contains('`'));
    });
    tick || refs(children(n)).iter().any(|&c| holds_tick(c))
}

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
        if let Some(node) = node.filter(|n| kind(*n) == NodeKind::Text && text(*n).starts_with('{'))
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
            }
            if !is_break(Some(node)) {
                continue;
            }
            self.line += 1;
            let later_div_fence = self
                .starts
                .first_div_line
                .is_some_and(|first| self.line >= first)
                && nodes
                    .get(at + 1)
                    .is_some_and(|n| kind(*n) == NodeKind::Text && text(*n).starts_with(":::"));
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
}

pub(super) fn escape_opener_lines<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    e: N<'t>,
    place: usize,
    starts: &Starts,
) {
    let top = refs(children(e));
    if !starts.paragraphs.contains(&place) && has_opener_shape(&top, 0) && !is_pending(c, &top, 0) {
        escape_line_start(w, c, &top, 0, e);
    }
    let line = i64::try_from(place / PLACE_COLUMNS).unwrap_or(0);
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
    for &(node, place) in &w.starts.clone() {
        if !has(node, "attrs") && !has(node, "lang") {
            escape_opener_lines(w, c, node, place, &starts);
        }
    }
}

/// Whether `e` was reported lost, or its inlines hold a lost soft break whose blank line split it (C2-W-124).
/// No spelling repairs either, and the loss is already reported at the node.
pub(super) fn lost_or_split(w: &Writer<'_>, e: V<'_>) -> bool {
    w.is_lost(e) || holds_lost_break(w, e)
}

pub(super) fn holds_lost_break(w: &Writer<'_>, e: V<'_>) -> bool {
    super::super::node::is_inline_parent(e)
        && children(e)
            .iter()
            .any(|n| (kind(n) == NodeKind::SoftBreak && w.is_lost(n)) || holds_lost_break(w, n))
}

/// Compares the blocks `es` of `owner`, as they were written, with their parse `as_`.
pub fn compare_blocks<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    es: Arr<'t>,
    as_: Arr<'_>,
    owner: N<'t>,
) {
    let before = c.changes();
    for (at, (e, a)) in es.iter().zip(as_).enumerate() {
        if !compare_block(w, c, e, a) {
            if kind(a) != NodeKind::Paragraph {
                repair_opened_line(w, c, &refs(children(e)), e, Some(a), None);
            }
            return resume_leaf_line(w, c, e, as_, at);
        }
        resume_ended_leaf(w, c, e, as_, at);
    }
    if es.len() == as_.len() || c.changes() > before || es.iter().any(|e| lost_or_split(w, e)) {
        return;
    }
    c.misaligned = true;
    let missing = es.get(as_.len());
    if let (true, Some(m)) = (kind(owner) == NodeKind::LineBlock, missing) {
        escape_line_start(w, c, &refs(children(m)), 0, m);
    } else if let (true, Some(m)) = (es.len() > as_.len(), missing) {
        missing_block(w, c, m);
    } else {
        c.losses.push((owner, None));
    }
}
