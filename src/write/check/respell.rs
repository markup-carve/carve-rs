//! Respelling a node that does not read back, step by step, and the lone
//! bracket and text note closer scans it relies on.

use super::super::inline::{
    AT_PAIRED_END, IN_BRACKET, IN_EMPHASIS, IN_NOTE, IN_STRONG, key_is_content,
};
use super::super::node::{N, children, has, id, text, written_inlines};
use super::super::state::{Attempt, Writer};
use super::{
    CONTENT_OPENER_STEP, Check, RESPELL_STEPS, RepairProcedure, change_form, closing_mark,
    escape_at, escape_content_line, escape_mark, has_other_form, is_escaped, refs, respell_step,
    sign_runs, stage_b_table,
};
use crate::ast::NodeKind;
use crate::view::V;
use crate::write::grammar::{self, byte};
use crate::write::node::kind;

pub(super) fn take_attempt<'t>(w: &mut Writer<'t>, n: usize) -> Attempt<'t> {
    let prior = w.sp.attempts.remove(&n);
    if let Some(journal) = w.attempts_journal.as_mut() {
        journal.push((n, prior.clone()));
    }
    prior.unwrap_or_default()
}

/// `beside`: the parse holds another construct from the place of the node on.
pub(super) fn respell<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    es: &[N<'t>],
    i: usize,
    beside: bool,
) -> bool {
    let ordered = c.procedure == RepairProcedure::StageB;
    if ordered && let Some(asked) = sign_runs::settled_run(w, c, es, i) {
        return asked;
    }
    if ordered && !candidates_beside_note(w, c, es, i) {
        let braceable = es.get(i).copied().filter(|e| {
            matches!(kind(*e), NodeKind::Emphasis | NodeKind::Strong) && has_other_form(w, c, *e)
        });
        if stage_b_table::repair(w, c, es, i) {
            return true;
        }
        // No C2-W-125 row covers a backtick, and no C2-W-088 candidate repairs a code span across the closer.
        if stage_b_table::lose_code_across_closer(w, c, es, i) {
            return false;
        }
        // A code span the tree lacks is a reported construct; its kind escapes replace the trial chain.
        if c.inline_context.unheld_code {
            return false;
        }
        // C2-W-088: braces do not hold a pair over a line that opens a block.
        if es.get(i).is_some_and(|e| w.form(*e) > 0) && escape_opened_lines(w, c, es, i) {
            return true;
        }
        // C2-W-069, C2-W-088: no row repairs the pair, so its content reads on past it and it takes the braced form.
        if let Some(pair) = braceable
            && !beside
            && c.constructs.is_empty()
            && !holds_escaped_bracket(c, pair)
        {
            change_form(c, pair);
            return true;
        }
        let before = c.trials.len();
        let respelled = respell_iterative(w, c, es, i);
        let rowless: Vec<_> = c
            .trials
            .get(before..)
            .unwrap_or_default()
            .iter()
            .map(|(n, at)| (id(*n), *at))
            .collect();
        c.rowless_trials.extend(rowless);
        return respelled;
    }
    respell_iterative(w, c, es, i)
}

/// Escapes the line openers in the content of `es[i]` as reported ones (C2-W-088), not as trials.
fn escape_opened_lines<'t>(w: &mut Writer<'t>, c: &mut Check<'t>, es: &[N<'t>], i: usize) -> bool {
    let before = c.escapes.len();
    if !escape_content_line(w, c, es, i) {
        return false;
    }
    let lines = c.escapes.get(before..).unwrap_or_default();
    (c.line_escapes).extend(lines.iter().map(|(line, at)| (id(*line), *at)));
    true
}

/// Whether the comparison asks for a backslash before a `[` in the content of `pair`, which can restore the bare form.
fn holds_escaped_bracket(c: &Check<'_>, pair: N<'_>) -> bool {
    texts_below(pair).into_iter().any(|node| {
        let is_bracket = |at: &usize| text(node).as_bytes().get(*at) == Some(&byte::LBRACKET);
        (c.marks.get(&id(node)))
            .is_some_and(|marks| marks.iter().any(|(at, escaped)| *escaped && is_bracket(at)))
    })
}

/// Whether the candidate steps repair the node instead of the rows: beside a text `^[`, in the last pass of a group
/// that every row lost.
fn candidates_beside_note<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    es: &[N<'t>],
    i: usize,
) -> bool {
    if !c.inline_context.text_note_in_list {
        return false;
    }
    w.candidates_repair_note()
        && sign_runs::joined_run_end(w, c, es, i).is_none()
        && !table_note(w, c, es, i)
}

/// C2-W-125 case five: a missing note whose content holds a `[` no later `]` closes takes the ordered row repair, even
/// beside a text `^[` (carve#6565), and keeps it once that `[` is escaped (carve-rs#5596).
fn table_note<'t>(w: &mut Writer<'t>, c: &Check<'t>, es: &[N<'t>], i: usize) -> bool {
    let Some(&e) = es.get(i) else { return false };
    if w.beside_note.table_notes.contains(&id(e)) {
        return true;
    }
    let unclosed = kind(e) == NodeKind::InlineFootnote
        && scan_lone_brackets(w, c, e)
            .iter()
            .any(|&(n, at, _)| text(n).as_bytes().get(at) == Some(&byte::LBRACKET));
    if unclosed {
        w.beside_note.table_notes.insert(id(e));
    }
    unclosed
}

/// The legacy candidate path tries one repair of a missing node per round.
pub(super) fn respell_iterative<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    es: &[N<'t>],
    i: usize,
) -> bool {
    let Some(&e) = es.get(i) else { return false };
    if let Some(result) = c.preflight_respell(w, es, i) {
        return result;
    }
    let mut attempt = take_attempt(w, id(e));
    let before = c.escapes.len();
    while attempt.step < RESPELL_STEPS {
        let step = attempt.step;
        attempt.step += 1;
        if !respell_step(w, c, es, i, step, &mut attempt) {
            continue;
        }
        // C2-W-125: a brace is case one, tried before the case an earlier step placed in the same text.
        if step != 11 {
            let new = c.escapes.get(before..).unwrap_or(&[]);
            let braces: Vec<usize> = new
                .iter()
                .filter(|&&(n, at)| text(n).as_bytes().get(at) == Some(&byte::LBRACE))
                .map(|&(n, _)| id(n))
                .collect();
            for &(n, at) in &attempt.escapes {
                if braces.contains(&id(n))
                    && text(n).as_bytes().get(at) != Some(&byte::LBRACE)
                    && is_escaped(w, c, n, at)
                {
                    c.ousted.push((n, at));
                }
            }
        }
        for &escape in c.escapes.get(before..).unwrap_or(&[]) {
            attempt.escapes.push(escape);
            if step != 15 && step != CONTENT_OPENER_STEP {
                c.trials.push(escape);
            }
        }
        // A deferred escape can leave another opener for the next round.
        if step == CONTENT_OPENER_STEP {
            attempt.step -= 1;
        }
        w.sp.attempts.insert(id(e), attempt);
        return true;
    }
    w.sp.attempts.insert(id(e), attempt);
    c.losses.push((e, None));
    false
}

pub(super) fn texts_below(node: V<'_>) -> Vec<V<'_>> {
    // One list for the whole subtree: a list per level copies the texts of a deep nest once for each level.
    fn collect<'t>(node: V<'t>, out: &mut Vec<V<'t>>) {
        for c in children(node) {
            if kind(c) == NodeKind::Text {
                out.push(c);
            } else {
                collect(c, out);
            }
        }
    }
    let mut out = Vec::new();
    collect(node, &mut out);
    out
}

/// `texts_below` with ruby pair text too, which only brackets reach (C2-A-175).
pub(super) fn written_texts_below(node: V<'_>) -> Vec<V<'_>> {
    fn collect<'t>(node: V<'t>, out: &mut Vec<V<'t>>) {
        for c in written_inlines(node) {
            if kind(c) == NodeKind::Text {
                out.push(c);
            } else {
                collect(c, out);
            }
        }
    }
    let mut out = Vec::new();
    collect(node, &mut out);
    out
}

/// C2-W-125 case five: the leading caret of a reference whose key is its content is written bare,
/// and takes the backslash only where the bare caret keeps the link from forming.
pub(super) fn escape_key_caret<'t>(w: &Writer<'t>, c: &mut Check<'t>, e: N<'t>) -> bool {
    if kind(e) != NodeKind::Link || c.flags & IN_NOTE != 0 || !key_is_content(e) {
        return false;
    }
    super::super::note_pairs::leading_caret_text(e)
        .is_some_and(|first| !is_escaped(w, c, first, 0) && escape_at(w, c, first, 0))
}

/// carve#6331: an opener `{^` in superscript text mixed with other content can take the superscript's closer.
pub(super) fn escape_content_opener<'t>(w: &Writer<'t>, c: &mut Check<'t>, e: N<'t>) -> bool {
    if kind(e) != NodeKind::Superscript || !has(e, "children") {
        return false;
    }
    let mut found = false;
    for child in children(e) {
        // A run made entirely of openers follows the ordinary repair and budget rule.
        if kind(child) != NodeKind::Text
            || text(child)
                .bytes()
                .all(|b| grammar::SUPERSCRIPT_OPEN.as_bytes().contains(&b))
        {
            continue;
        }
        let b = text(child).as_bytes();
        for at in 0..b.len().saturating_sub(1) {
            if b.get(at..at + 2) == Some(grammar::SUPERSCRIPT_OPEN.as_bytes()) {
                found |= escape_at(w, c, child, at);
            }
        }
    }
    found
}

pub(super) fn escape_lone_bracket<'t>(w: &Writer<'t>, c: &mut Check<'t>, e: N<'t>) -> bool {
    if !grammar::non_link_barrier(kind(e)) || !has(e, "children") {
        return false;
    }
    !lone_brackets(w, c, e).is_empty()
        || escape_mark(w, c, &refs(children(e)), 0, 0, byte::LBRACKET)
}

/// C2-W-125 case five: escapes each bracket of the content of `e` without a partner there, the `[` that
/// reads the node on and the `]` that ends it early. Returns the escapes, each with whether it stands
/// inside a mark of the content.
pub(in crate::write) fn lone_brackets<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    e: N<'t>,
) -> Vec<(N<'t>, usize, bool)> {
    let mut lone = scan_lone_brackets(w, c, e);
    lone.retain(|&(t, at, _)| escape_at(w, c, t, at));
    lone
}

pub(super) fn has_lone_bracket(w: &Writer<'_>, c: &Check<'_>, e: V<'_>) -> bool {
    !scan_lone_brackets(w, c, e).is_empty()
}

pub(super) fn scan_lone_brackets<'t>(
    w: &Writer<'_>,
    c: &Check<'_>,
    e: N<'t>,
) -> Vec<(N<'t>, usize, bool)> {
    let mut open: Vec<(N<'t>, usize, bool)> = Vec::new();
    let mut lone: Vec<(N<'t>, usize, bool)> = Vec::new();
    let mut content: Vec<(N<'t>, bool)> = children(e).iter().rev().map(|n| (n, false)).collect();
    while let Some((n, nested)) = content.pop() {
        if kind(n) == NodeKind::Text {
            let mut saw_closer = false;
            for (at, &b) in text(n).as_bytes().iter().enumerate() {
                saw_closer |= b == byte::RBRACKET;
                if !grammar::is_bracket(b) || is_escaped(w, c, n, at) {
                    continue;
                }
                if b == byte::LBRACKET {
                    // A note reference opener inside link text does not take
                    // the outer link's closing bracket (C2-W-125, row five).
                    if kind(e) == NodeKind::Link
                        && text(n).as_bytes().get(at + 1) == Some(&byte::CARET)
                        && saw_closer
                    {
                        continue;
                    }
                    open.push((n, at, nested));
                } else if open.pop().is_none() {
                    lone.push((n, at, nested));
                }
            }
        } else if closing_mark(kind(n)) != Some(byte::RBRACKET) {
            if kind(n) == NodeKind::Ruby {
                content.extend(written_inlines(n).into_iter().rev().map(|k| (k, true)));
            } else {
                content.extend(children(n).iter().rev().map(|k| (k, true)));
            }
        }
    }
    lone.extend(open);
    lone
}

/// The first write of a group of one paragraph places the backslashes the rounds would reach there, where no other
/// repair runs in the paragraph (C2-W-091 keeps a backslash an earlier round placed). Called on the first round of a
/// pass; the result tells the writes of the pass to place the backslash of case nine.
pub(super) fn content_flags(c: &Check<'_>, e: V<'_>) -> u32 {
    (c.flags & !AT_PAIRED_END)
        | match kind(e) {
            NodeKind::Emphasis => IN_EMPHASIS | AT_PAIRED_END,
            NodeKind::Strong => IN_STRONG | AT_PAIRED_END,
            NodeKind::Link => IN_BRACKET,
            _ => 0,
        }
}
