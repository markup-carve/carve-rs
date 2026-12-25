//! Comment closer repairs and the resync of a comparison after a mismatch.

use super::super::inline::with_read_line_ends;
use super::super::node::{
    N, children, id, is_break, newlines, s, same_type, source_newlines, span, text,
};
use super::super::state::Writer;
use super::{
    Check, Cursor, ParsedInlines, ParsedSpan, compare_written, escape_at, has_no_spelling,
    with_lost_content,
};
use crate::ast::NodeKind;
use crate::view::{Arr, V};
use crate::write::grammar::{self, byte, ch};
use crate::write::node::kind;

pub(super) fn brackets_before_comment(value: &str) -> Vec<usize> {
    let mut open = Vec::new();
    for (i, &b) in value.as_bytes().iter().enumerate() {
        if b == byte::LBRACKET {
            open.push(i);
        } else if b == byte::RBRACKET {
            open.pop();
        }
    }
    open
}

pub(super) fn repair_comment_closer<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    es: &[N<'t>],
    at: usize,
    e: V<'_>,
    a: V<'_>,
) {
    if kind(e) != NodeKind::Comment || kind(a) != NodeKind::Comment || s(e, "form") != Some("line")
    {
        return;
    }
    let before = at.checked_sub(1).and_then(|p| es.get(p)).copied();
    if !text(e).contains(ch::RBRACKET) && text(a).contains(ch::RBRACKET) {
        if !repair_bracket_before_comment(w, c, before) {
            repair_brace_before_comment(w, c, es, at);
        }
        return;
    }
    if !text(e).contains(ch::RBRACKET) || text(a).contains(ch::RBRACKET) {
        return;
    }
    let Some(b) = before.filter(|b| kind(b) == NodeKind::Text) else {
        return;
    };
    for bracket in brackets_before_comment(text(b)) {
        if escape_at(w, c, b, bracket) {
            return;
        }
    }
}

pub(super) fn repair_bracket_before_comment<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    before: Option<N<'t>>,
) -> bool {
    let Some(b) = before.filter(|b| kind(b) == NodeKind::Text) else {
        return false;
    };
    let v = text(b);
    if !v.contains("[{*{*") {
        return false;
    }
    if v.rfind(ch::LBRACKET)
        .and_then(|p| v.get(p..))
        .is_some_and(|r| r.contains("{*"))
    {
        return false;
    }
    v.ends_with([ch::RBRACKET, ch::CARET]) && escape_at(w, c, b, v.len() - 1)
}

pub(super) fn repair_brace_before_comment<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    es: &[N<'t>],
    at: usize,
) {
    for index in (0..at).rev() {
        let Some(&n) = es.get(index) else { continue };
        if is_break(Some(n)) {
            return;
        }
        if kind(n) != NodeKind::Text {
            continue;
        }
        let b = text(n).as_bytes();
        for brace in (0..b.len().saturating_sub(1)).rev() {
            if b.get(brace) == Some(&byte::LBRACE)
                && b.get(brace + 1)
                    .is_some_and(|x| grammar::COMMENT_RESCUE.has(*x))
                && escape_at(w, c, n, brace)
            {
                return;
            }
        }
    }
}

pub(super) fn set_anchor(es: &[N<'_>], as_: Arr<'_>, at: &mut Cursor) {
    if at.vi != 0 || at.aj != 0 {
        return;
    }
    if is_break(es.get(at.i).copied()) {
        at.anchor = None;
    } else if let Some((start, _)) = as_.get(at.j).and_then(span) {
        at.anchor = Some(at.i);
        at.anchor_byte = start;
    }
}

pub(super) fn resync<'t>(
    w: &mut Writer<'t>,
    c: &Check<'t>,
    es: &[N<'t>],
    as_: Arr<'_>,
    at: &mut Cursor,
) -> bool {
    let (Some(anchor), Some((_, failed_end))) = (at.anchor, as_.get(at.j).and_then(span)) else {
        return false;
    };
    let mut offset = at.anchor_byte;
    let mut j = at.j;
    let mut k = anchor;
    while let Some(&e) = es.get(k) {
        if is_break(Some(e)) {
            break;
        }
        while as_
            .get(j)
            .is_some_and(|a| span(a).is_none_or(|p| p.0 < offset))
        {
            j += 1;
        }
        if k > at.i
            && offset >= failed_end
            && as_.get(j).and_then(span).map(|p| p.0) == Some(offset)
        {
            at.i = k;
            at.j = j;
            at.vi = 0;
            at.aj = 0;
            return true;
        }
        // The node alone, not as a list of one (C2-W-088, C2-W-090).
        let own = super::super::inline::write_inline(w, e, c.flags);
        // Container prefixes on later lines would stand between the offsets.
        if own.contains('\n') && !spelled_at(c, offset, &own) {
            return false;
        }
        offset += own.len();
        k += 1;
    }
    false
}

/// Whether the written source of `c` holds `spelled` at byte `offset`.
fn spelled_at(c: &Check<'_>, offset: usize, spelled: &str) -> bool {
    c.source
        .as_deref()
        .and_then(|source| source.as_bytes().get(offset..offset + spelled.len()))
        .is_some_and(|bytes| bytes == spelled.as_bytes())
}

/// A paragraph can drop leading indentation of one supplied text while its
/// surviving suffix joins the next node. Resume behind the surviving suffix.
/// Behind a break nothing of a blank text survives, whatever node follows it.
pub(super) fn step_over_lost_text(es: &[N<'_>], as_: Arr<'_>, at: &mut Cursor) -> bool {
    let (Some(&expected), Some(actual)) = (es.get(at.i), as_.get(at.j)) else {
        return false;
    };
    if kind(expected) != NodeKind::Text || at.vi != 0 {
        return false;
    }
    let value = text(expected);
    let kept = value.trim_start_matches([' ', '\t']);
    if kind(actual) != NodeKind::Text {
        let starts_line = at.i == 0 || is_break(es.get(at.i - 1).copied());
        let lost = starts_line && kept.is_empty() && at.aj == 0;
        at.i += usize::from(lost);
        return lost;
    }
    if kept.len() == value.len()
        || !text(actual)
            .get(at.aj..)
            .is_some_and(|rest| rest.starts_with(kept))
    {
        return false;
    }
    at.i += 1;
    at.aj += kept.len();
    if at.aj == text(actual).len() {
        at.j += 1;
        at.aj = 0;
    }
    true
}

/// A repeated sign round: the comparison goes on behind the first break of the run at whose line the
/// parse holds a break of the run too, so that both start the same line again (carve#7899).
pub(super) fn resync_repeated_line<'t>(
    w: &mut Writer<'t>,
    flags: u32,
    es: &[N<'t>],
    as_: Arr<'_>,
    at: &mut Cursor,
) -> bool {
    let next_expected = |from: usize| {
        (from..es.len())
            .find(|&k| is_break(es.get(k).copied()))
            .unwrap_or(es.len())
    };
    let next_actual = |from: usize| {
        (from..as_.len())
            .find(|&k| is_break(as_.get(k)))
            .unwrap_or(as_.len())
    };
    let (mut i, mut j) = (next_expected(at.i), next_actual(at.j));
    while let (Some(&expected), Some(actual)) = (es.get(i), as_.get(j)) {
        let written =
            at.expected_lines
                .before(i, |k| es.get(k).copied(), |n| written_newlines(w, flags, n));
        let parsed = at.actual_lines.before(j, |k| as_.get(k), source_newlines);
        if written == parsed && same_type(expected, actual) {
            at.i = i + 1;
            at.j = j + 1;
            at.vi = 0;
            at.aj = 0;
            return true;
        }
        if written < parsed {
            i = next_expected(i + 1);
        } else {
            j = next_actual(j + 1);
        }
    }
    false
}

/// A failed comparison on one line cannot hide constructs on a later line of
/// the same paragraph. Resume only at breaks whose source lines still align.
pub(super) fn resync_next_line<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    es: &[N<'t>],
    as_: Arr<'_>,
    at: &mut Cursor,
) -> bool {
    let mut i = at.i + 1;
    while i < es.len() && !is_break(es.get(i).copied()) {
        i += 1;
    }
    let Some(j) = actual_break_after(es, as_, at, i) else {
        return false;
    };
    let (Some(&expected), Some(actual)) = (es.get(i), as_.get(j)) else {
        return false;
    };
    // The lines count within the run, not by `pos`: the source of the tree and the written group put the
    // paragraph on different lines, and a supplied tree has no positions. A parsed node counts the lines it spans,
    // so a line ending held in a reference key counts too (carve-rs#5727).
    if !same_type(expected, actual)
        || at.expected_lines.before(
            i,
            |k| es.get(k).copied(),
            |n| written_newlines(w, c.flags, n),
        ) != at.actual_lines.before(j, |k| as_.get(k), source_newlines)
    {
        return false;
    }
    if c.changes() == 0 {
        record_skipped_losses(w, c, es.get(at.i..i).unwrap_or_default(), as_, at.j, j);
    }
    // The aligned break can still have fields that the source lost.
    at.i = i;
    at.j = j;
    at.vi = 0;
    at.aj = 0;
    true
}

/// The line endings the writer spells for the tree node `n`, as the parse of the written text counts them with
/// `source_newlines`: also those of fields such as a verbatim reference key or an image alt (C2-W-075).
pub(super) fn written_newlines<'t>(w: &mut Writer<'t>, flags: u32, n: N<'t>) -> usize {
    if kind(n) == NodeKind::Text || is_break(Some(n)) {
        return newlines(n);
    }
    super::super::inline::write_inline(w, n, flags)
        .bytes()
        .filter(|&b| b == b'\n')
        .count()
}

/// The actual break that pairs with the expected break at `i`. Text values may contain line endings that the
/// reader turns into breaks; those breaks precede the anchor.
fn actual_break_after(es: &[N<'_>], as_: Arr<'_>, at: &Cursor, i: usize) -> Option<usize> {
    let embedded_breaks: usize = es
        .get(at.i..i.min(es.len()))
        .unwrap_or_default()
        .iter()
        .filter(|node| kind(**node) == NodeKind::Text)
        .map(|node| text(*node).bytes().filter(|byte| *byte == b'\n').count())
        .sum();
    let mut j = at.j;
    for skipped in 0..=embedded_breaks {
        while j < as_.len() && !is_break(as_.get(j)) {
            j += 1;
        }
        if j == as_.len() {
            return None;
        }
        if skipped < embedded_breaks {
            j += 1;
        }
    }
    Some(j)
}

fn record_skipped_losses<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    skipped: &[N<'t>],
    as_: Arr<'_>,
    from: usize,
    to: usize,
) {
    let mut actual_at = from;
    for &node in skipped {
        if let Some(found) = (actual_at..to).find(|&candidate| {
            as_.get(candidate)
                .is_some_and(|a| super::super::writer_equal(w, node, a))
        }) {
            actual_at = found + 1;
        } else {
            let field = (kind(node) == NodeKind::Text).then(|| "value".to_string());
            c.losses.push((node, field));
        }
    }
}

pub(super) fn compare_inlines<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    written: &[N<'t>],
    as_: Arr<'_>,
    owner: N<'t>,
) {
    let kept = with_read_line_ends(w, written);
    let reported = c.losses.len();
    c.inline_context.lost_line_end |= matches!(kept, std::borrow::Cow::Owned(_));
    compare_read_inlines(w, c, kept.as_ref(), as_, owner);
    if matches!(kept, std::borrow::Cow::Owned(_)) {
        drop_stand_in_losses(c, reported, written, &kept);
    }
}

/// The line end that a stand-in of `kept` stands for is reported already (C2-W-117).
fn drop_stand_in_losses<'t>(c: &mut Check<'t>, reported: usize, written: &[N<'t>], kept: &[N<'t>]) {
    let own: std::collections::HashSet<usize> = written.iter().map(|&n| id(n)).collect();
    let stand_ins: std::collections::HashSet<usize> = kept
        .iter()
        .map(|&n| id(n))
        .filter(|n| !own.contains(n))
        .collect();
    let behind = c.losses.split_off(reported.min(c.losses.len()));
    c.losses.extend(
        behind
            .into_iter()
            .filter(|(n, _)| !stand_ins.contains(&id(*n))),
    );
}

fn compare_read_inlines<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    written: &[N<'t>],
    as_: Arr<'_>,
    owner: N<'t>,
) {
    let outer_parsed = c.inline_context.parsed;
    let outer_text_note_in_list = c.inline_context.text_note_in_list;
    let outer_lines = std::mem::replace(&mut c.parsed_lines, ParsedSpan::of(as_));
    c.inline_context.parsed = ParsedInlines::of(as_, c.parsed_lines.as_deref());
    c.inline_context.text_note_in_list = written.iter().any(|node| {
        (kind(*node) == NodeKind::Text && text(*node).contains(grammar::INLINE_NOTE))
            || (matches!(kind(*node), NodeKind::Link | NodeKind::Span)
                && children(*node).first().is_some_and(|first| {
                    kind(first) == NodeKind::Text && text(first).starts_with(ch::CARET)
                }))
    });
    if w.sp.lost.is_empty() || !written.iter().any(|&n| has_no_spelling(w, n)) {
        let before = super::literal::Before::of(c);
        compare_written(w, c, written, as_, owner);
        if c.procedure == super::RepairProcedure::StageB {
            super::literal::repair(w, c, written, as_, &before);
        }
        c.inline_context.parsed = outer_parsed;
        c.inline_context.text_note_in_list = outer_text_note_in_list;
        c.parsed_lines = outer_lines;
        return;
    }
    let es = with_lost_content(w, written);
    let before = c.losses.len();
    compare_written(w, c, &es, as_, owner);
    // C2-A-175: the lost node is reported already; what its content reads as is no loss of its own.
    let mut at = before;
    while at < c.losses.len() {
        if c.losses
            .get(at)
            .is_some_and(|(n, _)| w.lost_content.contains_key(&id(*n)))
        {
            c.losses.remove(at);
        } else {
            at += 1;
        }
    }
    c.inline_context.parsed = outer_parsed;
    c.inline_context.text_note_in_list = outer_text_note_in_list;
    c.parsed_lines = outer_lines;
}
