//! Escapes the writer places at a reported offset: line starts, attribute lines,
//! owner marks, closers and extension names.

use super::super::cell_rows::ends_in_backslash;
use super::super::inline::{IN_CELL, first_from, invisible_text, is_line_comment, write_inlines};
use super::super::node::{N, children, has, id, is_break, s, text};
use super::super::state::{Attempt, Writer};
use super::placed_lines::holds_blank_line;
use super::split_text::ends_block_behind;
use super::{
    Check, RepairProcedure, change_form, escape_across_closer, escape_closer,
    escape_content_construct, escape_content_line, escape_content_opener, escape_key_caret,
    escape_lone_bracket, escape_mark, escape_nested_openers, escape_run_opener_at,
    escape_text_note, mark, refs, scan_lone_brackets,
};
use crate::ast::NodeKind;
use crate::view::{Arr, V};
use crate::write::grammar::{self, byte, ch};
use crate::write::node::kind;

pub(super) fn is_escaped(w: &Writer<'_>, c: &Check<'_>, node: V<'_>, at: usize) -> bool {
    if let Some(&asked) = c.marks.get(&id(node)).and_then(|m| m.get(&at)) {
        return asked;
    }
    let written = w.escapes_of(node);
    written.get(first_from(written, at)) == Some(&at)
}

/// Asks for a backslash before the byte `at` of the text node. False where that character takes none.
pub fn escape_at<'t>(w: &Writer<'t>, c: &mut Check<'t>, node: N<'t>, at: usize) -> bool {
    let b = text(node).as_bytes();
    if !b.get(at).is_some_and(u8::is_ascii_punctuation)
        || is_escaped(w, c, node, at)
        || !takes_backslash(w, node)
    {
        return false;
    }
    c.add_escape(node, at);
    mark(c, node, at, true);
    true
}

/// C2-A-175: the content of a lost wrapper takes the escapes of any other text. The parentheses the writer puts around
/// a ruby annotation are no text of the tree.
pub(super) fn takes_backslash(w: &Writer<'_>, node: N<'_>) -> bool {
    w.lost_content.get(&id(node)) != Some(&NodeKind::RubyPair)
}

pub(super) fn escape_at_opt<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    node: N<'t>,
    at: Option<usize>,
) -> bool {
    at.is_some_and(|at| escape_at(w, c, node, at))
}

/// The offsets at which a line that reads as a block opener can be made text, best first (C2-W-092).
/// Behind the blanks that start the line, which the parse drops (C2-B-027).
pub(super) fn opener_offsets(value: &str) -> Vec<usize> {
    let lead = value
        .bytes()
        .take_while(|&b| b == b' ' || b == b'\t')
        .count();
    let value = value.get(lead..).unwrap_or("");
    let mut offsets = Vec::new();
    if value.starts_with(grammar::HYPHEN_RUN) {
        offsets.push(lead + grammar::HYPHEN_OFFSET);
    }
    offsets.push(lead);
    if let Some(end) = grammar::ordered_offset(value).filter(|&end| end > 0) {
        offsets.push(lead + end);
    }
    offsets
}

/// The line that starts at `nodes[from]` opened a block: escapes its opener (C2-W-090, C2-W-092).
pub(super) fn escape_line_start<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    nodes: &[N<'t>],
    from: usize,
    owner: N<'t>,
) {
    c.misaligned = true;
    if escape_attribute_lines_above(w, c, nodes, from, owner) {
        return;
    }
    let first = nodes.get(from).copied();
    let before = c.escapes.len();
    if let Some(mark) = escape_run_opener_at(w, c, nodes, from) {
        for (n, at) in c.escapes.get(before..).unwrap_or(&[]) {
            c.line_escapes.insert((id(*n), *at));
        }
        escape_nested_openers(w, c, nodes, from, mark);
        return;
    }
    if first.is_some_and(|first| escape_nested_line_start(w, c, first)) {
        return;
    }
    let mut at = from + 1;
    while let Some(&n) = nodes.get(at) {
        if is_break(Some(n)) {
            break;
        }
        if kind(n) == NodeKind::Text && escape_at(w, c, n, 0) {
            return;
        }
        at += 1;
    }
    match first {
        Some(f) if has_other_form(w, c, f) => change_form(c, f),
        Some(f) if kind(f) == NodeKind::Text && loses_line_start(c, nodes, (from, f)) => {
            lose_value(c, f, 0);
        }
        _ => c.losses.push((first.unwrap_or(owner), None)),
    }
}

/// Whether the line that starts with the text `nodes[from]` is lost at the value of that text.
fn loses_line_start(c: &Check<'_>, nodes: &[N<'_>], (from, first): (usize, N<'_>)) -> bool {
    let before = from.checked_sub(1).and_then(|at| nodes.get(at)).copied();
    ends_block_behind(before, first) || !invisible_text(first) && in_cell_comment(c, nodes, from)
}

/// C2-W-067: whether `nodes[from]` stands behind a line comment in the row of its cell. The soft break before it is a
/// space there, so the comment takes the text and no line starts.
fn in_cell_comment(c: &Check<'_>, nodes: &[N<'_>], from: usize) -> bool {
    let nodes = nodes.get(..from).unwrap_or(nodes);
    // The backslash that ends a comment takes the one of the hard break behind it, so the row goes on.
    let ends_row = |at: usize, node| {
        let before = at.checked_sub(1).and_then(|before| nodes.get(before));
        kind(node) == NodeKind::HardBreak && !before.is_some_and(|node| ends_in_backslash(*node))
    };
    c.flags & IN_CELL != 0
        && nodes
            .iter()
            .enumerate()
            .rev()
            .take_while(|&(at, &node)| !ends_row(at, node))
            .any(|(_, &node)| is_line_comment(node))
}

/// A line can open a block inside its first inline node, as `*[e]: x*` does: the first text of that node takes the
/// backslash. In a link label it would change the reference key.
fn escape_nested_line_start<'t>(w: &Writer<'t>, c: &mut Check<'t>, root: N<'t>) -> bool {
    let Some(first) = first_text(root).filter(|first| id(*first) != id(root)) else {
        return false;
    };
    // The comparison and the opener lines can both report the line; one backslash repairs it.
    let reported = c.escaped.contains_key(&id(first))
        && text(first)
            .char_indices()
            .any(|(at, _)| c.own_escapes.contains(&(id(first), at)));
    if reported {
        return true;
    }
    let placed = opener_offsets(text(first))
        .into_iter()
        .find(|&at| escape_at(w, c, first, at));
    if let Some(at) = placed {
        // C2-W-088: the construct at the opener of a tree node is that node, so its repair reports no kind.
        c.line_escapes.insert((id(first), at));
        c.own_escapes.insert((id(first), at));
    }
    placed.is_some()
}

/// The first text at or below `root`, where no link or image label holds it.
fn first_text(root: N<'_>) -> Option<N<'_>> {
    let mut at = root;
    loop {
        match kind(at) {
            NodeKind::Text => return Some(at),
            NodeKind::Link | NodeKind::Image => return None,
            _ => at = children(at).first()?,
        }
    }
}

/// C2-I-028: the first lines of a block that are each a whole attribute block read as attribute lines, so the line
/// at `nodes[from]` behind them starts a block of its own; the first brace takes the backslash (C2-W-125 case one).
pub(super) fn escape_attribute_lines_above<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    nodes: &[N<'t>],
    from: usize,
    owner: N<'t>,
) -> bool {
    let Some(&first) = nodes.first() else {
        return false;
    };
    if from == 0
        || !is_break(nodes.get(from - 1).copied())
        || children(owner).first().map(id) != Some(id(first))
    {
        return false;
    }
    let mut line = String::new();
    for &n in nodes.get(..from).unwrap_or(&[]) {
        if is_break(Some(n)) {
            let t = line.trim_end_matches([' ', '\t']);
            if crate::attr::parse_block(t, 0).is_none_or(|(_, end)| end != t.len()) {
                return false;
            }
            line.clear();
        } else if kind(n) == NodeKind::Text {
            line.push_str(text(n));
        } else {
            return false;
        }
    }
    // C2-W-088: the bare parse held these braces as paragraph text, so the backslash reports no kind.
    let placed = escape_at(w, c, first, 0);
    if placed {
        c.own_escapes.insert((id(first), 0));
    }
    placed
}

pub(super) fn has_other_form(w: &Writer<'_>, c: &Check<'_>, node: V<'_>) -> bool {
    if w.form(node) > 0 || c.respelled.contains(&id(node)) {
        return false;
    }
    // C2-W-069: a pair braced for its content or place has no bare form; asking for one would only restart the rounds.
    if matches!(kind(node), NodeKind::Emphasis | NodeKind::Strong) {
        // Braces do not close a pair over a blank line either.
        return !w.braced_anyway.contains(&id(node)) && !holds_blank_line(node);
    }
    if kind(node) == NodeKind::Comment {
        return true;
    }
    has(node, "key") && w.recorded_raw(node).is_some()
}

/// The last text node below `node`, or `node` itself where it is one.
pub(in crate::write) fn last_text(node: Option<V<'_>>) -> Option<V<'_>> {
    let mut at = node?;
    loop {
        if kind(at) == NodeKind::Text {
            return Some(at);
        }
        at = children(at).last()?;
    }
}

/// The text that ends the last line of `node`, with no closing mark behind it.
pub(in crate::write) fn line_end_text(node: Option<V<'_>>) -> Option<V<'_>> {
    let mut at = node?;
    while !super::compare::is_leaf_block(at) && kind(at) != NodeKind::SnippetDefinition {
        at = children(at).last()?;
    }
    let last = children(at).last()?;
    (kind(at) != NodeKind::CellParagraph && kind(last) == NodeKind::Text).then_some(last)
}

pub(super) fn ends_line_with_cr(value: &str, at: usize) -> bool {
    value.as_bytes().get(past_blanks(value, at)) == Some(&b'\r')
}

/// C2-W-016: the last text of `group` where the lone CR that ends it is all the parse of `c` misses. That CR has no
/// spelling at a line end, so such a candidate reads back as far as any can.
pub(in crate::write) fn terminal_cr_loss<'t>(
    c: &Check<'t>,
    group: Arr<'t>,
) -> Option<(N<'t>, usize)> {
    let [(lost, field)] = c.losses.as_slice() else {
        return None;
    };
    if c.changes() > 0
        || c.misaligned
        || !(c.trials.is_empty() && c.constructs.is_empty() && c.opened_lines.is_empty())
        || field.as_deref() != Some("value")
        || last_text(group.last()).map(id) != Some(id(*lost))
    {
        return None;
    }
    let value = text(*lost);
    let cr = past_blanks(value, *c.value_at.get(&id(*lost))?);
    let tail = value.get(cr..)?.strip_prefix('\r')?;
    tail.bytes()
        .all(|b| matches!(b, b' ' | b'\t'))
        .then_some((*lost, cr))
}

pub(super) fn past_blanks(value: &str, at: usize) -> usize {
    let b = value.as_bytes();
    let mut k = at;
    while matches!(b.get(k), Some(b' ' | b'\t')) {
        k += 1;
    }
    k
}

/// C2-W-117: the value of text `e` does not read back from offset `at` on. A run of texts the writer joined
/// is reported at the text that holds that offset.
pub(super) fn lose_value<'t>(c: &mut Check<'t>, e: N<'t>, at: usize) {
    c.value_at.entry(id(e)).or_insert(at);
    c.losses.push((e, Some("value".into())));
}

pub(in crate::write) const fn closing_mark(k: NodeKind) -> Option<u8> {
    match k {
        k if grammar::bracket_barrier(k) => Some(byte::RBRACKET),
        _ => grammar::delimiter(k),
    }
}

pub(super) fn escape_end<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    t: Option<N<'t>>,
    braces: bool,
) -> bool {
    escape_end_before(w, c, t, braces, false)
}

/// `escape_end` for the last text of a node whose closer follows it. No closer starts with a bracket or a
/// backtick, so there only a backslash or a backtick reads on into it: `!`, `^` and `$` stay text.
pub(super) fn escape_end_before<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    t: Option<N<'t>>,
    braces: bool,
    closer: bool,
) -> bool {
    let Some(t) = t else { return false };
    let value = text(t);
    if let Some(&last) = value.as_bytes().last() {
        let joins = !closer || matches!(last, byte::ESCAPE | byte::TICK);
        if grammar::joins(last) && joins && escape_at(w, c, t, value.len() - 1) {
            return true;
        }
    }
    braces && escape_at_opt(w, c, t, value.rfind(ch::LBRACE))
}

pub(super) fn escape_in_content<'t>(w: &Writer<'t>, c: &mut Check<'t>, e: N<'t>) -> bool {
    let Some(m) = closing_mark(kind(e)) else {
        return false;
    };
    if !has(e, "children") {
        return false;
    }
    if c.procedure == RepairProcedure::StageB && m == byte::RBRACKET {
        let mut asked = false;
        for (node, at, _) in scan_lone_brackets(w, c, e) {
            if text(node).as_bytes().get(at) == Some(&byte::RBRACKET) {
                asked |= escape_at(w, c, node, at);
            }
        }
        if asked {
            return true;
        }
        if ends_in_read_label(c, e) {
            return false;
        }
    }
    let kids = refs(children(e));
    escape_closer(w, c, &kids, 0, 0, m)
        || (m == byte::RBRACKET && escape_mark(w, c, &kids, 0, 0, byte::LBRACKET))
}

/// C2-W-088: whether the balanced content of the link `e` ends in a text `[^` with only blanks behind it, where the
/// parse reads a construct. That opener is reported itself, so no closer before it asks for a backslash.
fn ends_in_read_label(c: &Check<'_>, e: N<'_>) -> bool {
    if kind(e) != NodeKind::Link
        || grammar::content_label(e)
        || c.inline_context.parsed.text_or_breaks()
    {
        return false;
    }
    for child in children(e).iter().rev() {
        if kind(child) != NodeKind::Text {
            return false;
        }
        let value = text(child).trim_end_matches([' ', '\t']);
        if !value.is_empty() {
            return value.ends_with(grammar::NOTE_REF);
        }
    }
    false
}

pub(super) fn joins_next(es: &[N<'_>], i: usize) -> bool {
    let value = i
        .checked_sub(1)
        .and_then(|p| es.get(p))
        .and_then(|n| last_text(Some(*n)))
        .map_or("", text);
    value.as_bytes().last().is_some_and(|&b| grammar::joins(b))
}

pub(super) fn escape_owner_mark<'t>(w: &Writer<'t>, c: &mut Check<'t>, e: N<'t>) -> bool {
    let Some(m) = c.owner.and_then(|o| closing_mark(kind(o))) else {
        return false;
    };
    if !has(e, "children") {
        return false;
    }
    let kids = refs(children(e));
    escape_closer(w, c, &kids, 0, 0, m)
        || (m == byte::RBRACKET && escape_mark(w, c, &kids, 0, 0, byte::LBRACKET))
}

pub(super) fn escape_before<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    es: &[N<'t>],
    i: usize,
) -> bool {
    let before = i
        .checked_sub(1)
        .and_then(|p| es.get(p))
        .and_then(|n| last_text(Some(*n)));
    let Some(&e) = es.get(i) else { return false };
    if escape_end(w, c, before, true) {
        if let Some((node, at)) = c.escapes.last() {
            c.before_node.push((*node, *at));
        }
        return true;
    }
    escape_name_sigil(w, c, before, e) || escape_before_extension(w, c, es, i)
}

/// C2-I-129: preserve an extension after a literal colon, including across braced comments.
pub(super) fn escape_before_extension<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    es: &[N<'t>],
    i: usize,
) -> bool {
    let Some(&e) = es.get(i) else { return false };
    if kind(e) != NodeKind::InlineExtension
        || !write_inlines(w, &[e], c.flags).starts_with(ch::EXTENSION)
    {
        return false;
    }
    let mut at = i;
    while at
        .checked_sub(1)
        .and_then(|i| es.get(i))
        .is_some_and(|node| kind(node) == NodeKind::Comment && s(node, "form") == Some("braced"))
    {
        at -= 1;
    }
    let Some(t) = at
        .checked_sub(1)
        .and_then(|p| es.get(p))
        .and_then(|n| last_text(Some(*n)))
    else {
        return false;
    };
    text(t).ends_with(ch::EXTENSION) && escape_at(w, c, t, text(t).len() - 1)
}

pub(super) fn escape_name_sigil<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    t: Option<N<'t>>,
    e: N<'t>,
) -> bool {
    let Some(t) = t else { return false };
    let flags = c.flags;
    if !write_inlines(w, &[e], flags).starts_with(ch::EXTENSION_BRACKET) {
        return false;
    }
    let b = text(t).as_bytes();
    if b.last()
        .is_some_and(|&b| grammar::EXTENSION_NOT_LAST.has(b))
    {
        return false;
    }
    let mut start = b.len();
    while start > 0
        && b.get(start - 1)
            .is_some_and(|&x| grammar::EXTENSION_REST.has(x))
    {
        start -= 1;
    }
    while start < b.len()
        && b.get(start)
            .is_some_and(|&x| !grammar::EXTENSION_START.has(x))
    {
        start += 1;
    }
    start < b.len()
        && start > 0
        && b.get(start - 1) == Some(&byte::EXTENSION)
        && (start < 2
            || b.get(start - 2)
                .is_none_or(|&b| !grammar::EXTENSION_EXCLUDED_BEFORE.has(b)))
        && escape_at(w, c, t, start - 1)
}

pub(super) fn escape_content_start<'t>(w: &Writer<'t>, c: &mut Check<'t>, e: N<'t>) -> bool {
    let Some(m) = closing_mark(kind(e)) else {
        return false;
    };
    let Some(first) = children(e).first() else {
        return false;
    };
    m != byte::RBRACKET
        && kind(first) == NodeKind::Text
        && text(first).as_bytes().first() == Some(&m)
        && escape_at(w, c, first, 0)
}

pub(super) fn escape_footnote_brace<'t>(w: &Writer<'t>, c: &mut Check<'t>, e: N<'t>) -> bool {
    if kind(e) != NodeKind::InlineFootnote {
        return false;
    }
    let kids = children(e);
    let (Some(first), Some(last)) = (kids.first(), kids.last()) else {
        return false;
    };
    if kind(first) != NodeKind::Text
        || kind(last) != NodeKind::Comment
        || s(last, "form") != Some("line")
    {
        return false;
    }
    if !kids
        .iter()
        .any(|n| matches!(kind(n), NodeKind::Strong | NodeKind::Emphasis))
    {
        return false;
    }
    let b = text(first).as_bytes();
    let brace = b.windows(2).position(|p| {
        p.first() == Some(&byte::LBRACE) && p.get(1).is_some_and(|&m| grammar::BARE.has(m))
    });
    escape_at_opt(w, c, first, brace)
}

pub(super) fn text_at<'t>(nodes: &[N<'t>], at: usize) -> Option<N<'t>> {
    nodes.get(at).copied().filter(|n| kind(n) == NodeKind::Text)
}

pub(super) fn escape_after<'t>(w: &Writer<'t>, c: &mut Check<'t>, es: &[N<'t>], i: usize) -> bool {
    let Some(node) = text_at(es, i + 1) else {
        return false;
    };
    if !escape_at(w, c, node, 0) {
        return false;
    }
    if let Some(&owner) = es.get(i) {
        c.behind.insert((id(node), 0), owner);
    }
    true
}

pub(super) fn escape_inside<'t>(w: &Writer<'t>, c: &mut Check<'t>, es: &[N<'t>], i: usize) -> bool {
    let t = es
        .get(i)
        .copied()
        .filter(|e| has(e, "children"))
        .and_then(|e| last_text(Some(e)));
    let closer = es.get(i).is_some_and(|&e| closing_mark(kind(e)).is_some());
    escape_end_before(w, c, t, true, closer)
}

pub(super) fn escape_closer_before_brace<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    es: &[N<'t>],
    i: usize,
) -> bool {
    let (Some(&e), Some(&next)) = (es.get(i), es.get(i + 1)) else {
        return false;
    };
    if kind(next) != NodeKind::Text || !text(next).starts_with(ch::RBRACE) {
        return false;
    }
    if !last_text(Some(e)).is_some_and(|t| text(t).contains(ch::LBRACE)) {
        return false;
    }
    escape_in_content(w, c, e)
}

pub(super) const RESPELL_STEPS: usize = 19;

pub(super) const CONTENT_OPENER_STEP: usize = 4;

pub(super) fn respell_step<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    es: &[N<'t>],
    i: usize,
    step: usize,
    attempt: &mut Attempt<'t>,
) -> bool {
    let Some(&e) = es.get(i) else { return false };
    match step {
        0 | 12 => escape_before(w, c, es, i),
        1 => escape_content_start(w, c, e),
        2 => escape_footnote_brace(w, c, e),
        3 => escape_content_construct(w, c, e),
        CONTENT_OPENER_STEP => escape_content_opener(w, c, e),
        5 => escape_across_closer(w, c, es, i),
        6 | 13 => escape_inside(w, c, es, i),
        7 => escape_closer_before_brace(w, c, es, i),
        8 => c.repair_note_or_tail(w, es, i),
        9 => {
            let before = c.escapes.len();
            let placed = escape_content_line(w, c, es, i);
            // The first line interrupts the paragraph; those behind it start blocks of the bare parse. As in carve-js,
            // a pair with a braced form reports no kind here.
            if c.inline_context.leaf == Some(NodeKind::Paragraph)
                && !matches!(kind(e), NodeKind::Strong | NodeKind::Emphasis)
            {
                let behind = c.escapes.iter().skip(before + 1);
                c.line_kinds
                    .extend(behind.map(|(line, at)| (id(*line), *at)));
            }
            placed
        }
        18 => escape_attribute_key(w, c, es.get(i..).unwrap_or(&[])),
        _ => late_respell_step(w, c, es.get(..i).unwrap_or(&[]), e, step, attempt),
    }
}

pub(super) fn late_respell_step<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    es: &[N<'t>],
    e: N<'t>,
    step: usize,
    attempt: &mut Attempt<'t>,
) -> bool {
    match step {
        10 => escape_owner_mark(w, c, e),
        11 => {
            if !has_other_form(w, c, e) {
                return false;
            }
            for (n, at) in attempt.escapes.drain(..) {
                c.retracted.push((n, at));
                mark(c, n, at, false);
            }
            change_form(c, e);
            true
        }
        14 => escape_in_content(w, c, e),
        15 => escape_lone_bracket(w, c, e),
        16 => escape_text_note(w, c, es),
        17 => escape_key_caret(w, c, e),
        _ => false,
    }
}

/// C2-W-125 case nine: the braced opener of `es[0]` reads as the key of a valid attribute block (C2-I-043). A key
/// that starts with `_` is valid only with a value (C2-I-031), so the `=` behind the key characters of the content
/// takes the backslash: an underline of `=.` is `{_\=._}`, of `a-b=c` is `{_a-b\=c_}`.
pub(super) fn escape_attribute_key<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    es: &[N<'t>],
) -> bool {
    let Some(first) = es
        .first()
        .and_then(|e| children(e).first())
        .filter(|f| kind(f) == NodeKind::Text)
    else {
        return false;
    };
    let b = text(first).as_bytes();
    let Some(equals) = b.iter().position(|&x| !crate::attr::name_char(x)) else {
        return false;
    };
    if b.get(equals) != Some(&byte::ASSIGN) {
        return false;
    }
    let spelled = write_inlines(w, es, c.flags);
    spelled.starts_with(ch::LBRACE)
        && crate::attr::parse_block(&spelled, 0).is_some()
        && escape_at(w, c, first, equals)
}
