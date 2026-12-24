//! C2-W-125 case six: signs of smart punctuation that the text behind them joins.

use super::super::node::{N, dash_width, has, id, text};
use super::super::state::Writer;
use super::{Check, is_escaped, text_at};
use crate::ast::{Node, NodeKind};
use crate::write::node::kind;
use crate::write::smart::source;

/// More characters behind a sign cannot change how the sign reads.
const TAIL_MAX: usize = 5;

/// One hyphen run of an inline list, or one other sign.
#[derive(Clone, Copy)]
pub(in crate::write) struct SignRun {
    list: (usize, usize),
    first: usize,
    last: usize,
    /// The reader takes the text behind the run into it, so the run does not form.
    joins: bool,
}

/// The last sign of the run of `es[i]` where the text behind that run joins it.
pub(super) fn joined_run_end(
    w: &mut Writer<'_>,
    c: &mut Check<'_>,
    es: &[N<'_>],
    i: usize,
) -> Option<usize> {
    let run = sign_run(w, c, es, i)?;
    run.joins.then_some(run.last)
}

/// Whether the run of `es[i]` already took the backslash of case six, `Some(true)` where this round asked for it: the
/// comparison then goes on behind the sign. The backslash of an earlier sign also restores the arrow behind the
/// joined text.
pub(super) fn settled_run(
    w: &mut Writer<'_>,
    c: &mut Check<'_>,
    es: &[N<'_>],
    i: usize,
) -> Option<bool> {
    let joined = if let Some(end) = joined_run_end(w, c, es, i) {
        text_at(es, end + 1)?
    } else {
        es.get(i).filter(|node| is_sign(**node))?;
        if text_merges_sign(w, es, i + 1) {
            return None;
        }
        if !stands_behind_joined(w, c, es, i) {
            return None;
        }
        text_at(es, i - 1)?
    };
    let asked = c.marks.get(&id(joined)).and_then(|marks| marks.get(&0));
    is_escaped(w, c, joined, 0).then_some(asked == Some(&true))
}

/// Whether the sign `es[i]` stands behind text that joins the sign before it or merges with `es[i]`.
fn stands_behind_joined(w: &mut Writer<'_>, c: &mut Check<'_>, es: &[N<'_>], i: usize) -> bool {
    let Some(before) = i.checked_sub(1) else {
        return false;
    };
    let joins = before.checked_sub(1).is_some_and(|sign| {
        text_at(es, before).is_some_and(|joined| tail_of(text(joined)) == text(joined))
            && joined_run_end(w, c, es, sign) == Some(sign)
            && !merges(w, es, before, 1)
    });
    joins || text_merges_sign(w, es, before)
}

/// Whether the backslash of an earlier sign restored the sign `es[i]`, and the text behind it still merges with the
/// next sign.
pub(in crate::write) fn restored_before_merge(
    w: &mut Writer<'_>,
    c: &mut Check<'_>,
    es: &[N<'_>],
    i: usize,
) -> bool {
    es.get(i).is_some_and(|node| is_sign(*node))
        && text_merges_sign(w, es, i + 1)
        && stands_behind_joined(w, c, es, i)
        && text_at(es, i - 1).is_some_and(|joined| is_escaped(w, c, joined, 0))
}

/// Whether the one character `es[i]` reads as one sign with the sign behind it, so that it takes a backslash of its own.
/// Longer text can merge behind its first character, or hold a sign itself.
fn text_merges_sign(w: &mut Writer<'_>, es: &[N<'_>], i: usize) -> bool {
    text_at(es, i).is_some_and(|node| text(node).len() == 1) && merges(w, es, i, 0)
}

/// Whether the text `es[i]` from the byte `from` on does not stay text before the sign behind it.
fn merges(w: &mut Writer<'_>, es: &[N<'_>], i: usize, from: usize) -> bool {
    let Some(value) = text_at(es, i).and_then(|node| text(node).get(from..)) else {
        return false;
    };
    let Some(&sign) = es.get(i + 1).filter(|node| is_sign(**node)) else {
        return false;
    };
    if value.is_empty() || tail_of(value) != value {
        return false;
    }
    let spelled = format!("{value}{}", source(sign));
    w.work_chars = w.work_chars.saturating_add(spelled.len());
    let arena = crate::Arena::for_input(&spelled);
    let nodes = crate::inline::parse_bare(&spelled, &arena);
    !matches!(nodes.first(), Some(Node::Text(start)) if start.value == value)
}

/// The run of the sign `es[i]`. Each dash of a run asks for it, so the last one read is kept.
fn sign_run(w: &mut Writer<'_>, c: &mut Check<'_>, es: &[N<'_>], i: usize) -> Option<SignRun> {
    if !is_sign(*es.get(i)?) {
        return None;
    }
    let list = (es.as_ptr() as usize, es.first().map_or(0, |n| id(*n)));
    if let Some(known) = c.sign_run
        && known.list == list
        && (known.first..=known.last).contains(&i)
    {
        return Some(known);
    }
    let dash = |at: usize| es.get(at).copied().and_then(dash_width).is_some();
    let (mut first, mut last) = (i, i);
    if dash(i) {
        while first > 0 && dash(first - 1) {
            first -= 1;
        }
        while dash(last + 1) {
            last += 1;
        }
    }
    let tail = tail_behind(es, last + 1);
    let signs: String = es
        .get(first..=last)
        .unwrap_or_default()
        .iter()
        .map(|n| source(*n))
        .collect();
    let run = SignRun {
        list,
        first,
        last,
        joins: !tail.is_empty() && tail_joins(w, &signs, &tail),
    };
    c.sign_run = Some(run);
    Some(run)
}

fn is_sign(node: N<'_>) -> bool {
    kind(node) == NodeKind::SmartPunctuation && !has(node, "attrs")
}

fn tail_of(value: &str) -> &str {
    let len = value
        .bytes()
        .take(TAIL_MAX)
        .take_while(|b| b"<>=!+-".contains(b))
        .count();
    value.get(..len).unwrap_or_default()
}

/// The characters behind a sign that can change how it reads, across the hyphen runs and the texts they fill.
fn tail_behind(es: &[N<'_>], from: usize) -> String {
    let value = text_at(es, from).map_or("", text);
    let mut tail = tail_of(value).to_string();
    if tail.is_empty() || tail.len() < value.len() {
        return tail;
    }
    let mut taken = 0;
    for &next in es.get(from + 1..).unwrap_or_default() {
        if dash_width(next).is_some() {
            tail.push_str(source(next));
            continue;
        }
        let value = match kind(next) {
            NodeKind::Text => text(next),
            NodeKind::SmartPunctuation => source(next),
            _ => "",
        };
        let piece = tail_of(value);
        tail.push_str(piece);
        taken += piece.len();
        // C2-A-040: adjacent texts read as one, so the tail goes on while a text is all tail.
        if kind(next) != NodeKind::Text
            || piece.is_empty()
            || piece.len() < value.len()
            || taken >= TAIL_MAX
        {
            break;
        }
    }
    tail
}

fn tail_joins(w: &mut Writer<'_>, signs: &str, tail: &str) -> bool {
    let spelled = format!("{signs}{tail}");
    w.work_chars = w.work_chars.saturating_add(spelled.len());
    let arena = crate::Arena::for_input(&spelled);
    let nodes = crate::inline::parse_bare(&spelled, &arena);
    let Some(Node::Text(start)) = nodes.first() else {
        return false;
    };
    // C2-W-088: a sign behind the plus or behind the whole source is reported and escaped as such.
    nodes.len() == 1 || (start.value != "+" && start.value != signs)
}
