//! C2-B-067, C2-W-088: a description list that no term opens is read as the lines of other blocks. Where these blocks
//! depend on more than its paragraphs, each line of the tree is found in the written source and compared with what the
//! parse holds there. The text beside a node over a blank line, which ends the block, is found in the same way. What
//! stands between these lines, as the marker of a list or a quote, is taken as the parse has it.

use super::super::blocks::title_quotes;
use super::super::inline::{IN_CELL, write_inlines};
use super::super::node::{N, children, id, is_break, is_inline_parent, outer_text, span};
use super::super::read_form::has_unknown_form;
use super::super::state::Writer;
use super::compare::compare_leaf_content;
use super::read_blocks::{Asked, drop_stand_ins};
use super::{Check, escape_line_start, refs};
use crate::ast::NodeKind;
use crate::hash::AddrSet;
use crate::view::{Arr, V};
use crate::write::Pool;
use crate::write::node::kind;
use serde_json::json;

/// Searches without a result before no further line is looked for, so that the search stays linear (C2-W-010).
const MAX_MISSES: usize = 8;

/// Where a line of the tree stands, and so what follows it in the source.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Slot {
    Line,
    Cell,
    Title,
}

impl Slot {
    /// Whether a line of this slot can end before `rest`.
    fn ends_before(self, rest: &[u8]) -> bool {
        if self == Self::Title {
            return rest.first() == Some(&b'"');
        }
        let blanks = rest.iter().take_while(|b| matches!(b, b' ' | b'\t'));
        let rest = rest.get(blanks.count()..).unwrap_or_default();
        matches!(
            (self, rest),
            (_, [b'\n', ..]) | (Self::Line, [b'\\', b'\n', ..]) | (Self::Cell, [b'|', ..])
        )
    }
}

/// The inlines of one line of the tree, and the bytes they take in the source.
struct PlacedLine<'t> {
    nodes: Vec<N<'t>>,
    start: usize,
    end: usize,
}

/// Compares the lines of `es`, among them a lost list, with the blocks `as_` of the parse that hold them. It only asks
/// for escapes and forms: a node that does not read back is part of the loss of its list. The forms of `c` from `forms`
/// on are those already asked for `es`. In place of the list, `is_split` tells of a lost node over a blank line.
pub(super) fn compare<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    es: Arr<'t>,
    as_: Arr<'_>,
    (forms, is_split): (usize, bool),
) {
    let is_unread = is_split || !w.sp.lost.is_empty() && es.iter().any(|e| has_unknown_form(w, e));
    if !is_unread {
        return;
    }
    let ends = as_.first().and_then(span).zip(as_.last().and_then(span));
    let (Some(source), Some(((from, _), (_, to)))) = (c.source.clone(), ends) else {
        return;
    };
    let line_end = source.get(to..).and_then(|rest| rest.find('\n'));
    let region = source
        .get(..line_end.map_or(source.len(), |at| to + at + 1))
        .unwrap_or(&source);
    let mut lines = placed_lines(w, region, es, from);
    let forms = c.forms.get(forms..).unwrap_or_default();
    let forms = forms.iter().map(|node| id(*node)).collect();
    lines.retain(|line| !line.nodes.iter().any(|node| is_repaired(c, &forms, *node)));
    let losses = std::mem::take(&mut c.losses);
    let value_at = std::mem::take(&mut c.value_at);
    let misaligned = c.misaligned;
    let mut asked = Asked::of(c);
    let mut comparison = Comparison {
        pool: w.pool,
        source: &source,
        lines: &lines,
        stand_ins: AddrSet::default(),
    };
    for leaf in parsed_leaves(w.pool, as_) {
        match leaf {
            ParsedLeaf::Block(block) => comparison.leaf(w, c, block),
            ParsedLeaf::Title(title) => comparison.leaf(w, c, title),
        }
    }
    c.losses = losses;
    c.value_at = value_at;
    c.misaligned = misaligned;
    asked.losses = c.losses.len();
    drop_stand_ins(c, &comparison.stand_ins, &asked);
}

/// What the source holds in one line, or a part of it beside a node over a blank line.
struct TreeLine<'t> {
    nodes: Vec<N<'t>>,
    slot: Slot,
    /// Whether it goes on behind another part of its line, and whether another part follows it there.
    behind_part: bool,
    before_part: bool,
}

/// Whether the source of `node` holds a blank line, which ends the block there. A code span is written without one.
pub(super) fn holds_blank_line(node: V<'_>) -> bool {
    let is_leaf = !matches!(kind(node), NodeKind::Text | NodeKind::Code);
    if is_leaf && let Some(value) = node.get("value").and_then(V::as_str) {
        return super::super::code_value::holds_blank_line(value);
    }
    is_inline_parent(node) && children(node).iter().any(holds_blank_line)
}

/// The parts of a line: a node over a blank line stands alone, since the parse has what follows it in another block. So
/// the marks of a node around it read as text, and its content is part of the line.
fn line_parts<'t>(line: &[N<'t>], slot: Slot) -> Vec<TreeLine<'t>> {
    let mut parts = vec![Vec::new()];
    add_parts(line, &mut parts);
    parts.retain(|nodes| !nodes.is_empty());
    let last = parts.len().saturating_sub(1);
    let parts = parts.into_iter().enumerate();
    let part = |(at, nodes)| TreeLine {
        nodes,
        slot,
        behind_part: at > 0,
        before_part: at < last,
    };
    parts.map(part).collect()
}

fn add_parts<'t>(nodes: &[N<'t>], parts: &mut Vec<Vec<N<'t>>>) {
    for &node in nodes {
        if !holds_blank_line(node) {
            match parts.last_mut() {
                Some(part) => part.push(node),
                None => parts.push(vec![node]),
            }
        } else if is_inline_parent(node) {
            parts.push(Vec::new());
            add_parts(&refs(children(node)), parts);
            parts.push(Vec::new());
        } else {
            parts.extend([vec![node], Vec::new()]);
        }
    }
}

/// The lines of `blocks` in the order of the source, each with its slot.
fn tree_lines(blocks: Arr<'_>) -> Vec<TreeLine<'_>> {
    let mut lines = Vec::new();
    let mut pending: Vec<_> = blocks.iter().rev().map(|node| (node, Slot::Line)).collect();
    while let Some((node, slot)) = pending.pop() {
        // C2-N-081: the source does not hold the children of an include.
        if kind(node) == NodeKind::Include {
            continue;
        }
        let (title, caption) = outer_text(node);
        lines.extend(title.map(|title| TreeLine {
            nodes: refs(title),
            slot: Slot::Title,
            behind_part: false,
            before_part: false,
        }));
        pending.extend(caption.map(|caption| (caption, Slot::Line)));
        if is_inline_parent(node) {
            let nodes = refs(children(node));
            let broken = nodes.split(|node| is_break(Some(*node)));
            lines.extend(broken.flat_map(|line| line_parts(line, slot)));
        } else {
            let slot = if kind(node) == NodeKind::TableCell {
                Slot::Cell
            } else {
                slot
            };
            pending.extend(children(node).iter().rev().map(|child| (child, slot)));
        }
    }
    lines
}

/// The lines of `blocks` that `source` holds from its byte `from` on.
fn placed_lines<'t>(
    w: &mut Writer<'t>,
    source: &str,
    blocks: Arr<'t>,
    mut from: usize,
) -> Vec<PlacedLine<'t>> {
    let mut placed = Vec::new();
    let mut misses = 0;
    for line in tree_lines(blocks) {
        let is_cell = line.slot == Slot::Cell;
        let mut spelled = write_inlines(w, &line.nodes, if is_cell { IN_CELL } else { 0 });
        if line.slot == Slot::Title {
            spelled = title_quotes(&spelled);
        }
        if without_blank_ends(&spelled, &line).is_empty() {
            continue;
        }
        let Some((start, end)) = find_spelled(source, &spelled, from, &line) else {
            misses += 1;
            if misses == MAX_MISSES {
                break;
            }
            continue;
        };
        from = end;
        let nodes = line.nodes;
        placed.push(PlacedLine { nodes, start, end });
    }
    placed
}

/// `spelled` without the blanks around it, which the source or its parse may not hold (C2-B-027), beside no other part of
/// `line`.
fn without_blank_ends<'s>(spelled: &'s str, line: &TreeLine<'_>) -> &'s str {
    let blanks = [' ', '\t'];
    let start = if line.behind_part {
        spelled
    } else {
        spelled.trim_start_matches(blanks)
    };
    if line.before_part {
        start
    } else {
        start.trim_end_matches(blanks)
    }
}

/// Where `spelled` stands from `from` on. A break in one of its nodes puts the prefix of the block before each further
/// line.
fn find_spelled(
    source: &str,
    spelled: &str,
    from: usize,
    line: &TreeLine<'_>,
) -> Option<(usize, usize)> {
    let mut start = None;
    let mut end = from;
    let blanks = [' ', '\t'];
    let mut lines = (without_blank_ends(spelled, line).split('\n').enumerate())
        .map(|(at, text)| {
            if at == 0 {
                text
            } else {
                text.trim_start_matches(blanks)
            }
        })
        .filter(|text| !text.is_empty())
        .peekable();
    while let Some(text) = lines.next() {
        let is_last = lines.peek().is_none();
        let text = if is_last {
            text
        } else {
            text.trim_end_matches(blanks)
        };
        let behind = match line.slot {
            _ if !is_last => Some(Slot::Line),
            _ if line.before_part => None,
            slot => Some(slot),
        };
        let found = find_line(source, text, end, behind)?;
        start = start.or(Some(found));
        end = found + text.len();
    }
    start.map(|start| (start, end))
}

/// Where `spelled` stands from `from` on, with the end that `slot` asks for behind it.
fn find_line(source: &str, spelled: &str, from: usize, slot: Option<Slot>) -> Option<usize> {
    let behind = |at: usize| source.as_bytes().get(at + spelled.len()..);
    (source.get(from..)?.match_indices(spelled))
        .map(|(at, _)| from + at)
        .find(|at| slot.is_none_or(|slot| behind(*at).is_some_and(|rest| slot.ends_before(rest))))
}

/// Whether this round already asked for an escape or a form at or below `node`: a second repair of one opener takes
/// another character.
fn is_repaired(c: &Check<'_>, forms: &AddrSet<usize>, node: N<'_>) -> bool {
    forms.contains(&id(node))
        || c.marks.contains_key(&id(node))
        || children(node)
            .iter()
            .any(|child| is_repaired(c, forms, child))
}

/// A block of the parse without blocks of its own, or the inlines of a title as a paragraph.
enum ParsedLeaf<'a, 't> {
    Block(V<'a>),
    Title(V<'t>),
}

/// The inlines of a parsed title as a paragraph. It lives in `pool`: what a comparison learns of a node is kept by
/// address.
fn title_paragraph<'t>(pool: &'t Pool, title: Arr<'_>) -> Option<V<'t>> {
    let (start, _) = span(title.first()?)?;
    let (_, end) = span(title.last()?)?;
    let inlines: Vec<_> = title.iter().map(V::to_value).collect();
    let pos = json!({"startOffset": start, "endOffset": end});
    let paragraph = json!({"type": "paragraph", "children": inlines, "pos": pos});
    Some(V::Json(pool.alloc(paragraph)))
}

/// The leaves of the parsed `blocks` in the order of the source.
fn parsed_leaves<'a, 't>(pool: &'t Pool, blocks: Arr<'a>) -> Vec<ParsedLeaf<'a, 't>> {
    let mut leaves = Vec::new();
    let mut pending: Vec<_> = blocks.iter().rev().collect();
    while let Some(node) = pending.pop() {
        let (title, caption) = outer_text(node);
        let title = title.and_then(|title| title_paragraph(pool, title));
        leaves.extend(title.map(ParsedLeaf::Title));
        pending.extend(caption);
        if is_inline_parent(node) || children(node).is_empty() {
            leaves.push(ParsedLeaf::Block(node));
        } else {
            pending.extend(children(node).iter().rev());
        }
    }
    leaves
}

/// One comparison of placed lines with the leaves of the parse.
struct Comparison<'t, 'c> {
    pool: &'t Pool,
    source: &'c str,
    /// The lines that no leaf holds yet.
    lines: &'c [PlacedLine<'t>],
    /// The nodes that only the parse has.
    stand_ins: AddrSet<usize>,
}

impl<'t, 'c> Comparison<'t, 'c> {
    fn leaf(&mut self, w: &mut Writer<'t>, c: &mut Check<'t>, leaf: V<'_>) {
        let Some((start, end)) = span(leaf) else {
            return;
        };
        let content = if is_inline_parent(leaf) {
            children(leaf)
        } else {
            Arr::empty()
        };
        self.openers(w, c, start, content.first().and_then(span).map(|at| at.0));
        let held = self.take_lines(|line| line.start < end);
        if held.is_empty() || content.is_empty() {
            return;
        }
        let nodes = self.expected(content, held);
        let owner = self.stand_in(N::Json(self.pool.alloc(json!({"type": "paragraph"}))));
        compare_leaf_content(w, c, owner, (&nodes, Some(&nodes)), leaf);
    }

    fn take_lines(&mut self, held: impl Fn(&PlacedLine<'t>) -> bool) -> &'c [PlacedLine<'t>] {
        let count = self.lines.iter().take_while(|line| held(line)).count();
        let (taken, rest) = self.lines.split_at(count);
        self.lines = rest;
        taken
    }

    /// C2-W-092: the lines whose start is the marker of the block of the parse at `leaf`, whose content starts at
    /// `content`.
    fn openers(&mut self, w: &Writer<'t>, c: &mut Check<'t>, leaf: usize, content: Option<usize>) {
        let openers = self.take_lines(|line| {
            line.start < leaf
                || content.map_or(line.start == leaf, |content| {
                    line.start < content && line.end > content
                })
        });
        for line in openers {
            if let Some(first) = line.nodes.first() {
                escape_line_start(w, c, &line.nodes, 0, *first);
            }
        }
    }

    /// The children `parsed` of a leaf with the nodes of `lines` in the place of what these were read as.
    fn expected(&mut self, parsed: Arr<'_>, lines: &[PlacedLine<'t>]) -> Vec<N<'t>> {
        let mut nodes = Vec::new();
        let mut lines = lines.iter().peekable();
        let start = parsed.first().and_then(span).map_or(0, |at| at.0);
        // An attribute line of the tree that the parse took for the paragraph below it.
        while let Some(line) = lines.next_if(|line| line.start < start) {
            nodes.extend(&line.nodes);
            nodes.push(self.stand_in(N::Json(self.pool.alloc(json!({"type": "soft_break"})))));
        }
        let mut at = 0;
        for child in parsed {
            let Some((start, end)) = span(child) else {
                continue;
            };
            at = at.max(start);
            while let Some(line) = lines.next_if(|line| line.start < end) {
                self.source_text(&mut nodes, at, line.start);
                nodes.extend(&line.nodes);
                at = line.end;
            }
            if at == start {
                nodes.push(self.stand_in(N::Json(self.pool.alloc(child.to_value()))));
            } else {
                self.source_text(&mut nodes, at, end);
            }
            at = at.max(end);
        }
        nodes
    }

    fn source_text(&mut self, nodes: &mut Vec<N<'t>>, from: usize, to: usize) {
        if from < to
            && let Some(value) = self.source.get(from..to)
        {
            let text = N::Json(self.pool.alloc(json!({"type": "text", "value": value})));
            nodes.push(self.stand_in(text));
        }
    }

    fn stand_in(&mut self, node: N<'t>) -> N<'t> {
        self.stand_ins.insert(id(node));
        node
    }
}
