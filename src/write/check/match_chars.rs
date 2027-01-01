//! Matching the written characters against the read-back text: the cursor and
//! its character steps.

use super::super::attrs::{BlockParts, brace_block};
use super::super::inline::IN_CELL;
use super::super::node::{N, attrs, children, id, is_break, text, written_inlines};
use super::super::state::Writer;
use super::split_text::blank_line_left;
use super::{
    Check, ParsedInlines, RepairProcedure, change_form, closing_mark, ends_line_with_cr, escape_at,
    escape_end, escape_in_content, escape_line_start, has_lone_bracket, has_other_form,
    holds_spelling, joins_next, last_text, lose_value, pass_unformed, past_blanks, refs,
    texts_below,
};
use crate::ast::NodeKind;
use crate::view::{Arr, V};
use crate::write::grammar::{self, byte, ch};
use crate::write::node::kind;

#[derive(Default)]
pub(super) struct Cursor {
    pub(super) i: usize,
    pub(super) vi: usize,
    pub(super) j: usize,
    pub(super) aj: usize,
    pub(super) anchor: Option<usize>,
    pub(super) anchor_byte: usize,
    pub(super) expected_lines: LineCount,
    pub(super) actual_lines: LineCount,
    /// Whether a node behind the cursor may still have a known place (`resume_by_place`).
    pub(super) seeks_places: bool,
    /// Per paired kind, the index behind the last parsed construct of another kind, found once per run.
    pub(super) constructs_end: [Option<usize>; 2],
}

impl Cursor {
    /// Whether the parse holds a construct other than `pair`, an emphasis or strong, from the cursor on.
    pub(super) fn is_beside_construct(&mut self, as_: Arr<'_>, pair: NodeKind) -> bool {
        let is_other = |read: V<'_>| {
            kind(read) != NodeKind::Text && !super::is_break(Some(read)) && kind(read) != pair
        };
        let [emphasis, strong] = &mut self.constructs_end;
        let known = if pair == NodeKind::Strong {
            strong
        } else {
            emphasis
        };
        let end = *known.get_or_insert_with(|| {
            let found = (0..as_.len())
                .rev()
                .find(|&j| as_.get(j).is_some_and(is_other));
            found.map_or(0, |j| j + 1)
        });
        self.j < end
    }
}

/// The line endings spelled before child `upto` of a run, counted forward so a paragraph is walked once.
#[derive(Default)]
pub(super) struct LineCount {
    upto: usize,
    lines: usize,
}

impl LineCount {
    pub(super) fn before<'v>(
        &mut self,
        at: usize,
        node: impl Fn(usize) -> Option<V<'v>>,
        mut count: impl FnMut(V<'v>) -> usize,
    ) -> usize {
        if at < self.upto {
            *self = Self::default();
        }
        while self.upto < at {
            self.lines += node(self.upto).map_or(0, &mut count);
            self.upto += 1;
        }
        self.lines
    }
}

/// C2-A-175: ruby pair text takes the escapes of a bracket, not those of a paired mark.
pub(super) fn mark_content(node: V<'_>, m: u8) -> Vec<V<'_>> {
    if m == byte::LBRACKET || m == byte::RBRACKET {
        written_inlines(node)
    } else {
        refs(children(node))
    }
}

pub(super) fn escape_mark<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    nodes: &[N<'t>],
    start: usize,
    from: usize,
    m: u8,
) -> bool {
    for (at, &node) in nodes.iter().enumerate().skip(start) {
        if kind(node) != NodeKind::Text {
            if escape_mark(w, c, &mark_content(node, m), 0, 0, m) {
                return true;
            }
            continue;
        }
        let b = text(node).as_bytes();
        let begin = if at == start { from } else { 0 };
        for (k, &x) in b.iter().enumerate().skip(begin) {
            if x == m && escape_at(w, c, node, k) {
                return true;
            }
        }
    }
    false
}

/// `escape_mark` for the closing mark of a node that ended early; the escape is kept in `c.closers`.
pub(super) fn escape_closer<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    nodes: &[N<'t>],
    start: usize,
    from: usize,
    m: u8,
) -> bool {
    if !escape_mark(w, c, nodes, start, from, m) {
        return false;
    }
    if let Some(&(n, at)) = c.escapes.last() {
        c.closers.insert((id(n), at));
    }
    true
}

pub(super) fn closed_early<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    es: &[N<'t>],
    i: usize,
    vi: usize,
    owner: N<'t>,
) {
    let m = closing_mark(kind(owner));
    if matches!(kind(owner), NodeKind::Emphasis | NodeKind::Strong) && has_other_form(w, c, owner) {
        // C2-W-125: the parse read the neighbors behind the early closer otherwise; the next round reads them again.
        change_form(c, owner);
        c.cut = true;
    } else if m.is_some_and(|m| escape_closer(w, c, es, i, vi, m)) {
        c.cut = true;
    } else {
        // The wrapper has already read back. If a prior child changed and a
        // later construct is missing, name that construct rather than the
        // wrapper that still surrounds it (C2-W-124).
        let lost_child = es
            .get(i)
            .copied()
            .filter(|n| kind(*n) != NodeKind::Text && !c.losses.is_empty());
        c.losses.push((lost_child.unwrap_or(owner), None));
    }
}

pub(super) fn is_brace_line(node: Option<V<'_>>) -> bool {
    node.is_some_and(|n| {
        kind(n) == NodeKind::Text
            && text(n).starts_with(ch::LBRACE)
            && text(n).ends_with(ch::RBRACE)
    })
}

pub(super) fn opener_line(es: &[N<'_>], from: usize) -> usize {
    let mut at = from;
    while at + 2 < es.len()
        && is_brace_line(es.get(at).copied())
        && is_break(es.get(at + 1).copied())
    {
        at += 2;
    }
    at
}

pub(super) fn ended_early<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    es: &[N<'t>],
    i: usize,
    owner: N<'t>,
) {
    let line = if is_break(es.get(i).copied()) {
        es.get(i + 1).copied()
    } else {
        None
    };
    if let Some(l) = line.filter(|l| kind(l) == NodeKind::Text && ends_line_with_cr(text(l), 0)) {
        lose_value(c, l, past_blanks(text(l), 0));
        return;
    }
    let prev = i.checked_sub(1).and_then(|p| es.get(p)).copied();
    if i > 0 && !is_break(es.get(i).copied()) && escape_end(w, c, last_text(prev), false) {
        return;
    }
    if i > 0 && is_break(prev) {
        escape_line_start(w, c, es, opener_line(es, i), owner);
    } else if closing_mark(kind(owner)).is_some() {
        closed_early(w, c, es, i, 0, owner);
    } else if is_break(es.get(i).copied()) && i + 1 < es.len() {
        escape_line_start(w, c, es, opener_line(es, i + 1), owner);
    } else {
        c.losses.push((es.get(i).copied().unwrap_or(owner), None));
    }
}

pub(super) fn match_characters<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    e: N<'t>,
    a: V<'_>,
    at: &mut Cursor,
    es: &[N<'t>],
    owner: N<'t>,
) -> bool {
    let value = text(e).as_bytes();
    let other = text(a).as_bytes();
    let length = value
        .len()
        .saturating_sub(at.vi)
        .min(other.len().saturating_sub(at.aj));
    for k in 0..length {
        if value.get(at.vi + k) == other.get(at.aj + k) {
            continue;
        }
        // C2-W-067, C2-W-088: a cell holds a space in place of the line feed of a text.
        let is_cell = c.flags & IN_CELL != 0 && c.procedure == RepairProcedure::StageB;
        if is_cell && (value.get(at.vi + k), other.get(at.aj + k)) == (Some(&b'\n'), Some(&b' ')) {
            c.unread.push((e, Some(at.vi + k)));
            continue;
        }
        // C2-W-125: behind a content that ended early the parse holds the rest of that content as text, which opens nothing.
        if c.cut {
            return false;
        }
        // C2-W-124, C2-W-091: the parse drops the blanks that start a line. They are the loss of the text, and the
        // comparison goes on behind them, so that a construct there is reported in the same round.
        if is_blank(value.get(at.vi + k)) && at_line_start(e, es, at.i, at.vi + k, owner) {
            lose_line_start(c, e, at.vi + k);
            at.vi += k;
            at.aj += k;
            while is_blank(value.get(at.vi)) {
                at.vi += 1;
            }
            return match_characters(w, c, e, a, at, es, owner);
        }
        let target = row_one_brace(c, owner, e, at.vi + k);
        if !escape_at(w, c, e, target) {
            lose_value(c, e, at.vi + k);
        } else if at.vi + k == 0
            && let Some(&prior) =
                at.i.checked_sub(1)
                    .and_then(|i| es.get(i))
                    .filter(|prior| closing_mark(kind(**prior)) == value.first().copied())
        {
            c.behind.insert((id(e), 0), prior);
        }
        return false;
    }
    at.vi += length;
    at.aj += length;
    if at.aj == other.len() {
        at.j += 1;
        at.aj = 0;
    }
    true
}

/// C2-W-125 case one: the brace behind the character at `at` of `e` where the two differ first. It can read on past the
/// closer of `owner`.
fn row_one_brace(c: &Check<'_>, owner: N<'_>, e: N<'_>, at: usize) -> usize {
    let is_brace = text(e).as_bytes().get(at + 1) == Some(&byte::LBRACE);
    let is_asked = c.procedure == RepairProcedure::StageB && closing_mark(kind(owner)).is_some();
    at + usize::from(is_brace && is_asked)
}

pub(super) fn is_blank(b: Option<&u8>) -> bool {
    matches!(b, Some(b' ' | b'\t'))
}

/// Whether the offset `at` of `e`, the node `es[i]` of `owner`, starts a line of the written content.
pub(super) fn at_line_start(e: V<'_>, es: &[N<'_>], i: usize, at: usize, owner: V<'_>) -> bool {
    if at > 0 {
        return text(e).as_bytes().get(at - 1) == Some(&b'\n');
    }
    if i > 0 {
        return is_break(es.get(i - 1).copied());
    }
    drops_first_blanks(owner)
}

/// Whether the parse drops the blanks at the start of the content of `owner`. A line of a line block keeps them.
pub(super) fn drops_first_blanks(owner: V<'_>) -> bool {
    matches!(
        kind(owner),
        NodeKind::Paragraph
            | NodeKind::CellParagraph
            | NodeKind::Heading
            | NodeKind::DefinitionTerm
    )
}

/// C2-W-088: the blanks at offset `at` of the text `e` start a line, so they count as absent and are still reported.
pub(super) fn lose_line_start<'t>(c: &mut Check<'t>, e: N<'t>, at: usize) {
    if c.procedure == RepairProcedure::StageB {
        c.unread.push((e, Some(at)));
    } else {
        lose_value(c, e, at);
    }
}

/// Where the construct `a` starts in `e`: past the blanks that start a line, which the parse drops (a lost value,
/// C2-W-124), except for a comment, whose source holds them (C2-I-023).
pub(super) fn construct_start(
    e: V<'_>,
    es: &[N<'_>],
    at: &Cursor,
    a: V<'_>,
    owner: V<'_>,
) -> usize {
    let b = text(e).as_bytes();
    if kind(a) == NodeKind::Comment || !at_line_start(e, es, at.i, at.vi, owner) {
        return at.vi;
    }
    let mut start = at.vi;
    while is_blank(b.get(start)) {
        start += 1;
    }
    start
}

pub(super) fn starts_with_closer(node: V<'_>, next: Option<V<'_>>) -> bool {
    closing_mark(kind(node)).is_some_and(|m| {
        next.is_some_and(|n| kind(n) == NodeKind::Text && text(n).as_bytes().first() == Some(&m))
    })
}

/// C2-W-117: whether the parse holds all of the last text `t` of the leaf block `owner` but the line feeds at its end,
/// which are a loss of the text and not of the block.
fn only_line_feeds_left(t: N<'_>, es: &[N<'_>], at: &Cursor, owner: N<'_>) -> bool {
    at.vi > 0
        && at.i + 1 == es.len()
        && super::compare::is_leaf_block(owner)
        && (text(t).get(at.vi..)).is_some_and(|rest| rest.bytes().all(|b| b == b'\n'))
}

/// C2-W-151: whether the parse ended and only empty texts, or at the end of a leaf block blanks, are left of a content that
/// lost a line end or the start of a line. The comparison goes on past such a loss, and what is left here is none. An empty
/// text behind a break is a loss of its own (C2-W-117).
pub(super) fn ends_in_blanks(
    c: &Check<'_>,
    (es, as_): (&[N<'_>], Arr<'_>),
    at: &Cursor,
    owner: N<'_>,
    unread_before: usize,
) -> bool {
    let lost_blanks = c.inline_context.lost_blanks || c.unread.len() > unread_before;
    if at.j < as_.len() || !lost_blanks {
        return false;
    }
    let blanks: &[char] = if super::compare::is_leaf_block(owner) {
        &[' ', '\t']
    } else {
        &[]
    };
    let mut left = es.get(at.i..).unwrap_or_default().iter().enumerate();
    left.all(|(i, node)| {
        let from = if i == 0 { at.vi } else { 0 };
        let before = (at.i + i).checked_sub(1).and_then(|before| es.get(before));
        kind(*node) == NodeKind::Text
            && (from > 0 || !text(*node).is_empty() || !is_break(before.copied()))
            && attrs(*node).is_none()
            && (text(*node).get(from..)).is_some_and(|rest| rest.trim_matches(blanks).is_empty())
    })
}

/// Where the rest of the text `t` starts, if no source spells that rest.
fn unspellable_from(t: N<'_>, es: &[N<'_>], at: &Cursor, owner: N<'_>) -> Option<usize> {
    if kind(t) == NodeKind::Text && ends_line_with_cr(text(t), at.vi) {
        return Some(past_blanks(text(t), at.vi));
    }
    let is_lost = only_line_feeds_left(t, es, at, owner) || blank_line_left(t, es, at, owner);
    is_lost.then_some(at.vi)
}

pub(super) fn parse_ends_in_text<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    es: &[N<'t>],
    at: &Cursor,
    owner: N<'t>,
) -> bool {
    // C2-W-125: the node before read on into this text; once its repair closes it in place, the text reads as written.
    if c.cut {
        return false;
    }
    let cur = es.get(at.i).copied();
    if let Some(t) = cur
        && let Some(from) = unspellable_from(t, es, at, owner)
    {
        lose_value(c, t, from);
        return false;
    }
    let prev = at.i.checked_sub(1).and_then(|p| es.get(p)).copied();
    if at.vi == 0
        && let (Some(p), Some(t)) = (prev, cur)
    {
        if starts_with_closer(p, Some(t)) && repairs_inside(c, p) {
            // The node read on into this text; its own repair ends it.
            return false;
        }
        if starts_with_closer(p, Some(t)) && escape_at(w, c, t, 0) {
            c.behind.insert((id(t), 0), p);
            return false;
        }
    }
    if at.vi == 0 && at.i > 0 && is_break(prev) {
        escape_line_start(w, c, es, opener_line(es, at.i), owner);
    } else if closing_mark(kind(owner)).is_some() {
        closed_early_in_text(w, c, es, at, owner);
    } else {
        c.losses.push((owner, None));
    }
    false
}

/// `closed_early`, keeping where the text starts in the parse when its own closer took the backslash (C2-W-088).
fn closed_early_in_text<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    es: &[N<'t>],
    at: &Cursor,
    owner: N<'t>,
) {
    let placed = c.escapes.len();
    closed_early(w, c, es, at.i, at.vi, owner);
    let Some(&(node, offset)) = c.escapes.last().filter(|_| c.escapes.len() > placed) else {
        return;
    };
    if es.get(at.i).is_some_and(|t| id(*t) == id(node))
        && c.closers.contains(&(id(node), offset))
        && at.anchor == Some(at.i)
    {
        c.text_starts.insert(id(node), (at.anchor_byte, c.flags));
    }
}

/// Whether this round escapes in the content of `node`: a bracket of C2-W-125, or the opener of a
/// construct the parse holds there, which already keeps `node` from reading on (C2-W-088).
pub(super) fn repairs_inside(c: &Check<'_>, node: V<'_>) -> bool {
    !c.escaped.is_empty() && texts_below(node).into_iter().any(|t| c.escapes_in(id(t)))
}

pub(super) fn after_text_node<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    es: &[N<'t>],
    as_: Arr<'_>,
    at: &mut Cursor,
    owner: N<'t>,
    aligned: bool,
) -> bool {
    at.i += 1;
    at.vi = 0;
    if at.aj == 0 || es.get(at.i).is_some_and(|n| kind(n) == NodeKind::Text) {
        return true;
    }
    if es.get(at.i).is_none() {
        read_on_past_text(w, c, es, as_, at, owner, aligned);
    } else if at.j + 1 >= as_.len()
        && matches!(kind(owner), NodeKind::Emphasis | NodeKind::Strong)
        && !joins_next(es, at.i)
        && !es.get(at.i).is_some_and(|&n| {
            reads_as_text(w, c, n) || holds_spelling(w, c, n, as_.get(at.j), at.aj)
        })
    {
        closed_early(w, c, es, at.i, 0, owner);
    } else {
        return pass_unformed(w, c, es, as_, at);
    }
    false
}

/// Whether the first or last text of a pair with a braced form left holds the pair's own bare mark at its edge.
fn mark_at_content_edge(w: &Writer<'_>, c: &Check<'_>, owner: N<'_>) -> bool {
    if !matches!(kind(owner), NodeKind::Emphasis | NodeKind::Strong) || !has_other_form(w, c, owner)
    {
        return false;
    }
    let Some(mark) = closing_mark(kind(owner)) else {
        return false;
    };
    let bare = |node: V<'_>, at: usize| {
        text(node).as_bytes().get(at) == Some(&mark) && !super::is_escaped(w, c, node, at)
    };
    let first = children(owner).first();
    first.is_some_and(|n| kind(n) == NodeKind::Text && bare(n, 0))
        || last_text(Some(owner)).is_some_and(|n| bare(n, text(n).len().saturating_sub(1)))
}

fn read_on_past_text<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    es: &[N<'t>],
    read: Arr<'_>,
    at: &Cursor,
    owner: N<'t>,
    aligned: bool,
) {
    if absorbed_text_field(c, es, read, at, owner, aligned) {
        return;
    }
    // C2-W-069: a content mark glued to a delimiter of the pair could close it, so the braced form holds it. The
    // parse took the text behind the pair into it, so nothing there asks this round.
    if mark_at_content_edge(w, c, owner) {
        change_form(c, owner);
        c.cut = true;
        return;
    }
    if !escape_reading_brace(w, c, owner)
        && !escape_in_content(w, c, owner)
        && !escape_end(w, c, last_text(Some(owner)), true)
    {
        c.losses.push((owner, None));
    }
}

/// A written attribute suffix absorbed by a surviving text changes its value.
fn absorbed_text_field<'t>(
    c: &mut Check<'t>,
    es: &[N<'t>],
    read: Arr<'_>,
    at: &Cursor,
    owner: N<'t>,
    aligned: bool,
) -> bool {
    let Some(&node) = at.i.checked_sub(1).and_then(|i| es.get(i)) else {
        return false;
    };
    let Some(other) = read.get(at.j).filter(|n| kind(*n) == NodeKind::Text) else {
        return false;
    };
    if !aligned {
        return false;
    }
    let suffix = brace_block(
        node,
        &BlockParts {
            pipes: c.flags & IN_CELL != 0,
            ..BlockParts::default()
        },
    );
    if suffix.is_empty() {
        return false;
    }
    if text(other).get(at.aj..) != Some(suffix.as_str()) {
        return false;
    }
    if !super::match_nodes::intact_inline_structure(c, owner, es, read) {
        return false;
    }
    c.losses.push((node, Some("value".to_string())));
    true
}

/// C2-W-125 case one, tried before the closer of case five: the last bare `{` of the content of
/// `owner` glued before a mark opens a braced construct that reads on past the end of `owner`.
fn escape_reading_brace<'t>(w: &Writer<'t>, c: &mut Check<'t>, owner: N<'t>) -> bool {
    let Some(t) = last_text(Some(owner)) else {
        return false;
    };
    let b = text(t).as_bytes();
    let brace = b.iter().rposition(|&x| x == byte::LBRACE);
    let Some(at) = brace.filter(|&at| b.get(at + 1).is_some_and(|&m| grammar::is_braced_mark(m)))
    else {
        return false;
    };
    // C2-I-049: a trailing text delimiter joins the bare closer into a run.
    // Repair that delimiter directly. The brace did not consume the closer.
    let at = match closing_mark(kind(owner)) {
        Some(mark)
            if grammar::BARE.has(mark)
                && b.get(at + 1..) == Some(&[mark])
                && w.form(owner) == 0
                && !w.braced_anyway.contains(&id(owner)) =>
        {
            at + 1
        }
        _ => at,
    };
    if !escape_at(w, c, t, at) {
        return false;
    }
    // A backslash of C2-W-125 gives no kind, and the parse behind the read-on content is not compared.
    c.closers.insert((id(t), at));
    c.cut = true;
    true
}

/// C2-W-125 case one, C2-W-088: the brace ending the content of `owner` reads with its closing mark as a braced
/// opener, so `owner` reads on. That repairs the tree's own node and gives no kind.
pub(super) fn reads_into_closer(owner: V<'_>, n: V<'_>, at: usize) -> bool {
    text(n).as_bytes().get(at) == Some(&byte::LBRACE)
        && at + 1 == text(n).len()
        && last_text(Some(owner)).is_some_and(|t| id(t) == id(n))
        && closing_mark(kind(owner)).is_some_and(|m| m != byte::RBRACKET)
}

/// C2-I-055: content that ends in a braced opener of its own pair, as `{/` in an emphasis, takes the pair's closer
/// and a `}` behind it as the closer of that opener.
pub(super) fn ends_in_own_opener(pair: V<'_>) -> bool {
    let mark = match kind(pair) {
        NodeKind::Emphasis => ch::EMPHASIS,
        NodeKind::Strong => ch::STRONG,
        _ => return false,
    };
    children(pair)
        .last()
        .filter(|n| kind(*n) == NodeKind::Text)
        .and_then(|n| text(n).strip_suffix(mark))
        .is_some_and(|before| before.ends_with(ch::LBRACE))
}

/// A note or extension that a lone bracket of its content keeps from forming reads as text.
pub(super) fn reads_as_text(w: &Writer<'_>, c: &Check<'_>, node: V<'_>) -> bool {
    grammar::non_link_barrier(kind(node)) && has_lone_bracket(w, c, node)
}

#[derive(Clone, Copy, Default)]
pub(in crate::write) struct InlineContext {
    pub(in crate::write) parsed: ParsedInlines,
    pub(in crate::write) text_note_in_list: bool,
    /// The block whose inline children are under comparison; None in a caption and other slots.
    pub(in crate::write) leaf: Option<NodeKind>,
    /// C2-W-088: the parse of the leaf block holds a code span the tree does not; its opener is reported.
    pub(in crate::write) unheld_code: bool,
    /// C2-W-022, C2-W-117: a line lost its end, or a row of a cell its first blanks, so no parse equals the group.
    pub(in crate::write) lost_blanks: bool,
}
