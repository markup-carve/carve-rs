//! C2-B-067, C2-W-088: a description list that no term opens is read as the lines of other blocks. Where these blocks
//! depend on more than its paragraphs, each line of the tree is found in the written source and compared with what the
//! parse holds there. The text beside a node over a blank line, which ends the block, is found in the same way. What
//! stands between these lines, as the marker of a list or a quote, is taken as the parse has it.

use super::super::blocks::{claimed_fence, title_quotes};
use super::super::inline::{IN_CELL, without_breaks_around, write_inlines};
use super::super::node::{N, children, id, is_break, is_inline_parent, outer_text, s, span, text};
use super::super::read_form::has_unknown_form;
use super::super::state::Writer;
use super::compare::compare_leaf_content;
use super::match_chars::Cursor;
use super::read_blocks::{Asked, drop_stand_ins};
use super::{Check, escape_line_start, refs};
use crate::ast::NodeKind;
use crate::hash::{AddrMap, AddrSet};
use crate::view::{Arr, V};
use crate::write::Pool;
use crate::write::node::kind;
use serde_json::json;
use std::borrow::Cow;

/// Searches without a result before no further line is looked for, so that the search stays linear (C2-W-010).
const MAX_MISSES: usize = 8;

const BLANKS: [char; 2] = [' ', '\t'];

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
        ) || self == Self::Cell && ends_in_hard_break(rest)
    }
}

/// C2-L-035: whether `rest` is the backslash of a hard break at the end of its cell.
fn ends_in_hard_break(rest: &[u8]) -> bool {
    let [b'\\', rest @ ..] = rest else {
        return false;
    };
    let end = rest.iter().find(|b| !matches!(b, b' ' | b'\t'));
    matches!(end, Some(b'\n' | b'|'))
}

/// Where a line of the tree, or a part of it beside a node over a blank line, stands.
#[derive(Clone, Copy)]
struct Ends {
    slot: Slot,
    /// Whether it goes on behind another part of its line, and whether another part follows it there.
    behind_part: bool,
    before_part: bool,
}

impl Ends {
    fn whole(slot: Slot) -> Self {
        Self {
            slot,
            behind_part: false,
            before_part: false,
        }
    }

    /// `spelled` without the blanks around it, which the source or its parse may not hold (C2-B-027), beside no other
    /// part of the line.
    fn without_blanks(self, spelled: &str) -> &str {
        let start = if self.behind_part {
            spelled
        } else {
            spelled.trim_start_matches(BLANKS)
        };
        if self.before_part {
            start
        } else {
            start.trim_end_matches(BLANKS)
        }
    }
}

/// A line of the tree or a part of it, or the text of a block that holds no inlines, which is only passed over.
enum TreeLine<'t> {
    Inlines(Vec<N<'t>>, Ends),
    Opaque(Cow<'t, str>),
}

/// The inlines of one line of the tree, and the bytes they take in the source.
struct PlacedLine<'t> {
    nodes: Vec<N<'t>>,
    start: usize,
    end: usize,
    /// The first byte of its nodes, as far as known.
    places: Vec<(N<'t>, usize)>,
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
        places: AddrMap::default(),
    };
    for leaf in parsed_leaves(w.pool, as_) {
        match leaf {
            ParsedLeaf::Block(block) => comparison.leaf(w, c, block),
            ParsedLeaf::Made(_, paragraph) => comparison.leaf(w, c, paragraph),
        }
    }
    c.losses = losses;
    c.value_at = value_at;
    c.misaligned = misaligned;
    asked.losses = c.losses.len();
    drop_stand_ins(c, &comparison.stand_ins, &asked);
}

/// Whether the value of a node holds a blank line, which ends the block there. A code span is written without one.
pub(super) fn holds_blank_line(node: V<'_>) -> bool {
    let is_leaf = !matches!(kind(node), NodeKind::Text | NodeKind::Code);
    if is_leaf && let Some(value) = node.get("value").and_then(V::as_str) {
        return super::super::code_value::holds_blank_line(value);
    }
    is_inline_parent(node) && children(node).iter().any(holds_blank_line)
}

/// Whether a node over a blank line splits the leaf block `block`.
pub(super) fn splits(block: N<'_>) -> bool {
    is_inline_parent(block) && holds_blank_line(block)
}

/// C2-W-124: the comparison ends at the first node that splits a block, so each further one is reported here. The losses
/// of `c` from `from` on are those of `blocks`.
pub(super) fn lose_split_nodes<'t>(c: &mut Check<'t>, blocks: Arr<'t>, from: usize) {
    let lost = c.losses.get(from..).unwrap_or_default();
    let lost: AddrSet<usize> = lost.iter().map(|(node, _)| id(*node)).collect();
    let nodes = blocks.iter().filter(|block| splits(*block));
    let nodes = nodes.flat_map(|block| children(block).iter());
    let unread = nodes.filter(|node| holds_blank_line(*node) && !is_below(&lost, *node));
    c.losses.extend(unread.map(|node| (node, None)));
}

fn is_below(lost: &AddrSet<usize>, node: N<'_>) -> bool {
    lost.contains(&id(node))
        || is_inline_parent(node) && children(node).iter().any(|child| is_below(lost, child))
}

/// The parts of a line: a node over a blank line stands alone, since the parse has what follows it in another block. So
/// the marks of a node around it read as text, and its content is part of the line.
fn line_parts<'t>(line: &[N<'t>], slot: Slot) -> Vec<TreeLine<'t>> {
    let mut parts = vec![Vec::new()];
    add_parts(line, &mut parts);
    parts.retain(|nodes| !nodes.is_empty());
    let last = parts.len().saturating_sub(1);
    let parts = parts.into_iter().enumerate();
    let part = |(at, nodes)| {
        let ends = Ends {
            slot,
            behind_part: at > 0,
            before_part: at < last,
        };
        TreeLine::Inlines(nodes, ends)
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

/// The lines of `blocks` in the order of the source.
fn tree_lines(blocks: Arr<'_>) -> Vec<TreeLine<'_>> {
    let mut lines = Vec::new();
    let mut pending: Vec<_> = blocks.iter().rev().map(|node| (node, Slot::Line)).collect();
    while let Some((node, slot)) = pending.pop() {
        // C2-N-081: the source does not hold the children of an include.
        if kind(node) == NodeKind::Include {
            continue;
        }
        let (title, caption) = outer_text(node);
        lines.extend(title.map(|title| TreeLine::Inlines(refs(title), Ends::whole(Slot::Title))));
        pending.extend(caption.map(|caption| (caption, Slot::Line)));
        if let Some(text) = opaque_text(node) {
            lines.push(TreeLine::Opaque(text));
        } else if holds_only_text_cells(node) {
            lines.extend(row_lines(node));
        } else if is_inline_parent(node) {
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

/// The text of a block that the parse reads no inlines in.
fn opaque_text(node: N<'_>) -> Option<Cow<'_, str>> {
    let block = claimed_fence(node).unwrap_or(node);
    match (kind(block), s(block, "form")) {
        (NodeKind::Comment, Some("braced")) => None,
        (NodeKind::Comment, Some("line")) => Some(Cow::Owned(text(block).replace('\n', " "))),
        (NodeKind::CodeBlock | NodeKind::RawBlock | NodeKind::Comment, _) => {
            Some(Cow::Borrowed(text(block)))
        }
        _ => None,
    }
}

fn is_cell_text(block: N<'_>) -> bool {
    kind(block) == NodeKind::CellParagraph
}

fn holds_only_text_cells(node: N<'_>) -> bool {
    kind(node) == NodeKind::TableRow
        && (children(node).iter()).all(|cell| children(cell).iter().all(is_cell_text))
}

/// C2-L-035: a cell breaks only at a hard break, and what follows the break stands in the next row of the source.
fn row_lines(row: N<'_>) -> Vec<TreeLine<'_>> {
    let mut rows: Vec<Vec<TreeLine<'_>>> = Vec::new();
    for cell in children(row) {
        let nodes: Vec<_> = (children(cell).iter())
            .flat_map(|b| refs(children(b)))
            .collect();
        for (at, line) in nodes.split(is_row_end).enumerate() {
            if rows.len() == at {
                rows.push(Vec::new());
            }
            if let Some(row) = rows.get_mut(at) {
                row.extend(line_parts(line, Slot::Cell));
            }
        }
    }
    rows.into_iter().flatten().collect()
}

fn is_row_end(node: &N<'_>) -> bool {
    kind(*node) == NodeKind::HardBreak
}

/// The lines of `blocks` that `source` holds from its byte `from` on.
fn placed_lines<'t>(
    w: &mut Writer<'t>,
    source: &str,
    blocks: Arr<'t>,
    mut from: usize,
) -> Vec<PlacedLine<'t>> {
    let mut placed = Vec::new();
    // A body that is not found does not end the search: the texts behind it can still be found.
    let mut misses = 0;
    let mut missed_bodies = 0;
    for line in tree_lines(blocks) {
        let (nodes, ends, spelled) = match line {
            TreeLine::Opaque(_) if missed_bodies == MAX_MISSES => continue,
            TreeLine::Opaque(text) => (None, Ends::whole(Slot::Line), text),
            TreeLine::Inlines(nodes, ends) => {
                let spelled = spelled_line(w, &nodes, ends.slot);
                (Some(nodes), ends, Cow::Owned(spelled))
            }
        };
        if spelled.trim().is_empty() {
            continue;
        }
        let Some((start, end)) = find_spelled(source, &spelled, from, ends) else {
            if nodes.is_none() {
                missed_bodies += 1;
                continue;
            }
            misses += 1;
            if misses == MAX_MISSES {
                break;
            }
            continue;
        };
        from = end;
        let Some(nodes) = nodes else { continue };
        let places = node_places(w, &nodes, ends.slot, (source, start, end));
        let nodes = match ends.slot {
            Slot::Cell => without_breaks_around(&nodes).to_vec(),
            Slot::Line | Slot::Title => nodes,
        };
        placed.push(PlacedLine {
            nodes,
            start,
            end,
            places,
        });
    }
    placed
}

/// The places of `nodes`, a line that stands in `source` from `start` to `end`: all of a cell, or the first.
fn node_places<'t>(
    w: &mut Writer<'t>,
    nodes: &[N<'t>],
    slot: Slot,
    (source, start, end): (&str, usize, usize),
) -> Vec<(N<'t>, usize)> {
    if slot != Slot::Cell || nodes.len() < 2 {
        return nodes
            .first()
            .map(|node| (*node, start))
            .into_iter()
            .collect();
    }
    let mut places = Vec::new();
    let mut from = start;
    for &node in nodes {
        let spelled = spelled_line(w, &[node], slot);
        let spelled = spelled.trim_matches(BLANKS);
        let text = source.get(from..end).unwrap_or_default();
        if let Some(at) = text.find(spelled).filter(|_| !spelled.is_empty()) {
            places.push((node, from + at));
            from += at + spelled.len();
        }
    }
    places
}

fn spelled_line<'t>(w: &mut Writer<'t>, nodes: &[N<'t>], slot: Slot) -> String {
    match slot {
        Slot::Line => write_inlines(w, nodes, 0),
        // C2-L-035: a cell writes a soft break as a space.
        Slot::Cell => write_inlines(w, nodes, IN_CELL).replace('\n', " "),
        Slot::Title => title_quotes(&write_inlines(w, nodes, 0)),
    }
}

/// Where `spelled` stands from `from` on. A break in one of its nodes puts the prefix of the block before each further
/// line.
fn find_spelled(source: &str, spelled: &str, from: usize, ends: Ends) -> Option<(usize, usize)> {
    let mut start = None;
    let mut end = from;
    let mut lines = (ends.without_blanks(spelled).split('\n').enumerate())
        .map(|(at, text)| {
            if at == 0 {
                text
            } else {
                text.trim_start_matches(BLANKS)
            }
        })
        .filter(|text| !text.is_empty())
        .peekable();
    while let Some(text) = lines.next() {
        let is_last = lines.peek().is_none();
        let text = if is_last {
            text
        } else {
            text.trim_end_matches(BLANKS)
        };
        let behind = match ends.slot {
            _ if !is_last => Some(Slot::Line),
            _ if ends.before_part => None,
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

/// A block of the parse without blocks of its own, or the inlines of a title or of a row of a cell as a paragraph.
enum ParsedLeaf<'a, 't> {
    Block(V<'a>),
    /// With the offset where it starts.
    Made(usize, V<'t>),
}

impl ParsedLeaf<'_, '_> {
    fn start(&self) -> usize {
        match self {
            Self::Block(node) => span(*node).map_or(0, |at| at.0),
            Self::Made(start, _) => *start,
        }
    }
}

/// `content` of the parse as a paragraph. It lives in `pool`: what a comparison learns of a node is kept by
/// address.
fn made_leaf<'a, 't>(pool: &'t Pool, content: &[N<'_>]) -> Option<ParsedLeaf<'a, 't>> {
    let (start, _) = span(*content.first()?)?;
    let (_, end) = span(*content.last()?)?;
    let inlines: Vec<_> = content.iter().map(|node| node.to_value()).collect();
    let pos = json!({"startOffset": start, "endOffset": end});
    let paragraph = json!({"type": "paragraph", "children": inlines, "pos": pos});
    Some(ParsedLeaf::Made(start, V::Json(pool.alloc(paragraph))))
}

/// The leaves of the parsed `blocks` in the order of the source.
fn parsed_leaves<'a, 't>(pool: &'t Pool, blocks: Arr<'a>) -> Vec<ParsedLeaf<'a, 't>> {
    let mut leaves = Vec::new();
    let mut pending: Vec<_> = blocks.iter().rev().collect();
    while let Some(node) = pending.pop() {
        let (title, caption) = outer_text(node);
        leaves.extend(title.and_then(|title| made_leaf(pool, &refs(title))));
        pending.extend(caption);
        if is_inline_parent(node) && span(node).is_none() {
            // C2-L-035: a cell across rows has no position, and the lines of the next cell stand between its own.
            let content = refs(children(node));
            leaves.extend((content.split(is_row_end)).filter_map(|line| made_leaf(pool, line)));
        } else if is_inline_parent(node) || children(node).is_empty() {
            leaves.push(ParsedLeaf::Block(node));
        } else {
            pending.extend(children(node).iter().rev());
        }
    }
    leaves.sort_by_key(ParsedLeaf::start);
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
    /// The first byte of the nodes that start a line or stand between two.
    places: AddrMap<usize, usize>,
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
        c.places = Some(std::mem::take(&mut self.places));
        compare_leaf_content(w, c, owner, (&nodes, Some(&nodes)), leaf);
        c.places = None;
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
                for &(node, start) in &line.places {
                    self.places.entry(id(node)).or_insert(start);
                }
                nodes.extend(&line.nodes);
                at = line.end;
            }
            if at == start {
                let node = self.stand_in(N::Json(self.pool.alloc(child.to_value())));
                self.places.insert(id(node), start);
                nodes.push(node);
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
            self.places.insert(id(text), from);
            nodes.push(self.stand_in(text));
        }
    }

    fn stand_in(&mut self, node: N<'t>) -> N<'t> {
        self.stand_ins.insert(id(node));
        node
    }
}

/// Moves the cursor behind a difference to the next node of a known place where a node of the parse starts too. False
/// where there is none, and then there is none for a later difference of this run either.
pub(super) fn resume_by_place(c: &Check<'_>, es: &[N<'_>], as_: Arr<'_>, at: &mut Cursor) -> bool {
    let failed = as_.get(at.j).and_then(span);
    let (true, Some(places), Some((_, end))) = (at.seeks_places, &c.places, failed) else {
        return false;
    };
    let starts = |j: usize| as_.get(j).map(|node| span(node).map_or(0, |at| at.0));
    let mut j = at.j;
    for (i, node) in es.iter().enumerate().skip(at.i + 1) {
        let Some(&place) = places.get(&id(*node)).filter(|place| **place >= end) else {
            continue;
        };
        while starts(j).is_some_and(|start| start < place) {
            j += 1;
        }
        if starts(j) == Some(place) {
            (at.i, at.j, at.vi, at.aj) = (i, j, 0, 0);
            return true;
        }
    }
    at.seeks_places = false;
    false
}
