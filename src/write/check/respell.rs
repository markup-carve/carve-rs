//! Respelling a node that does not read back, step by step, and the lone
//! bracket and text note closer scans it relies on.

use super::super::inline::{
    AT_PAIRED_END, IN_BRACKET, IN_EMPHASIS, IN_NOTE, IN_STRONG, key_is_content,
};
use super::super::node::{N, children, has, id, is_break, text, written_inlines};
use super::super::state::{Attempt, Writer};
use super::{
    CONTENT_OPENER_STEP, Check, RESPELL_STEPS, RepairProcedure, closing_mark, escape_at,
    escape_mark, holds_caret_pair, is_escaped, refs, respell_step, sign_runs, stage_b_table,
};
use crate::ast::NodeKind;
use crate::view::{Arr, V};
use crate::write::grammar::{self, byte, ch};
use crate::write::node::kind;

pub(super) fn take_attempt<'t>(w: &mut Writer<'t>, n: usize) -> Attempt<'t> {
    let prior = w.sp.attempts.remove(&n);
    if let Some(journal) = w.attempts_journal.as_mut() {
        journal.push((n, prior.clone()));
    }
    prior.unwrap_or_default()
}

pub(super) fn respell<'t>(w: &mut Writer<'t>, c: &mut Check<'t>, es: &[N<'t>], i: usize) -> bool {
    let ordered = c.procedure == RepairProcedure::StageB;
    if ordered && let Some(asked) = sign_runs::settled_run(w, c, es, i) {
        return asked;
    }
    // C2-W-125 rows apply to emphasis and strong too; their other form is left to the candidate steps.
    if ordered
        && (!c.inline_context.text_note_in_list
            || sign_runs::joined_run_end(w, c, es, i).is_some()
            || table_note(w, c, es, i))
    {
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

/// C2-W-125 case five: a missing note whose content holds a `[` no later `]` closes takes the ordered row repair, even
/// beside a text `^[` (carve#6565), and keeps it once that `[` is escaped (carve-rs#5596).
pub(super) fn table_note<'t>(w: &mut Writer<'t>, c: &Check<'t>, es: &[N<'t>], i: usize) -> bool {
    let Some(&e) = es.get(i) else { return false };
    if w.table_notes.contains(&id(e)) {
        return true;
    }
    let unclosed = kind(e) == NodeKind::InlineFootnote
        && scan_lone_brackets(w, c, e)
            .iter()
            .any(|&(n, at, _)| text(n).as_bytes().get(at) == Some(&byte::LBRACKET));
    if unclosed {
        w.table_notes.insert(id(e));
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
    let mut out = Vec::new();
    for c in children(node) {
        if kind(c) == NodeKind::Text {
            out.push(c);
        } else {
            out.extend(texts_below(c));
        }
    }
    out
}

pub(super) fn holds_ruby(node: V<'_>) -> bool {
    children(node)
        .iter()
        .any(|c| kind(c) == NodeKind::Ruby || holds_ruby(c))
}

/// `texts_below` with ruby pair text too, which only brackets reach (C2-A-175).
pub(super) fn written_texts_below(node: V<'_>) -> Vec<V<'_>> {
    if kind(node) != NodeKind::Ruby && !holds_ruby(node) {
        return texts_below(node);
    }
    let mut out = Vec::new();
    for c in written_inlines(node) {
        if kind(c) == NodeKind::Text {
            out.push(c);
        } else {
            out.extend(written_texts_below(c));
        }
    }
    out
}

/// C2-I-089, C2-W-125: a text `^[` before the node that reads as a note closing only through a caret
/// pair in it is text, and its caret pairs are ordinary brackets, so the node in its span does not
/// form. Its bracket takes the backslash (C2-W-090); escaping one can make the next `^[` such a note,
/// so each of them takes one.
pub(super) fn escape_text_note<'t>(w: &Writer<'t>, c: &mut Check<'t>, before: &[N<'t>]) -> bool {
    let base = before.as_ptr() as usize;
    let from = c.note_scan.map_or(0, |(nodes, end, retracted)| {
        if nodes == base && end <= before.len() && retracted == c.retracted.len() {
            end
        } else {
            0
        }
    });
    let mut asked = false;
    for &t in before.iter().skip(from) {
        if kind(t) != NodeKind::Text {
            continue;
        }
        let b = text(t).as_bytes();
        for at in 0..b.len().saturating_sub(1) {
            if b.get(at..at + 2) == Some(grammar::INLINE_NOTE.as_bytes())
                && !is_escaped(w, c, t, at)
                && !is_escaped(w, c, t, at + 1)
            {
                asked |= escape_at(w, c, t, at + 1);
            }
        }
    }
    c.note_scan = Some((base, before.len(), c.retracted.len()));
    asked
}

/// C2-W-125 case five: the leading caret of a reference whose key is its content is written bare,
/// and takes the backslash only where the bare caret keeps the link from forming.
pub(super) fn escape_key_caret<'t>(w: &Writer<'t>, c: &mut Check<'t>, e: N<'t>) -> bool {
    if kind(e) != NodeKind::Link || c.flags & IN_NOTE != 0 || !key_is_content(e) {
        return false;
    }
    children(e).first().is_some_and(|f| {
        kind(f) == NodeKind::Text
            && text(f).starts_with(ch::CARET)
            && !is_escaped(w, c, f, 0)
            && escape_at(w, c, f, 0)
    })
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

pub fn seed_text_note_closers<'t>(w: &mut Writer<'t>, group: Arr<'t>) -> usize {
    let mut found = Vec::new();
    let mut links = Vec::new();
    let mut pending: Vec<N<'t>> = group.iter().collect();
    while let Some(node) = pending.pop() {
        super::super::node::for_each_slot(node, false, &mut |kids, _, _| {
            scan_text_note_closers(w, kids, &mut found, &mut links);
            pending.extend(kids.iter());
        });
    }
    let count = found.len();
    for (n, at) in found {
        w.add_escape(n, at);
    }
    w.case_eight_links.extend(links.into_iter().map(id));
    count
}

/// Whether a link below `doc` has text that starts with a caret.
pub(super) fn scan_text_note_closers<'t>(
    w: &Writer<'_>,
    kids: Arr<'t>,
    found: &mut Vec<(N<'t>, usize)>,
    links: &mut Vec<N<'t>>,
) {
    if !kids
        .iter()
        .any(|k| kind(k) == NodeKind::Link && holds_caret_pair(k))
    {
        return;
    }
    let mut scan = NoteScan::default();
    for k in kids {
        if kind(k) == NodeKind::Text {
            scan.text(k, found);
        } else if kind(k) == NodeKind::Link && holds_caret_pair(k) && scan.keep(found) {
            if !grammar::content_label(k) && bare_authored_caret(w, k) {
                links.push(k);
            }
        } else if !scan.kept && !is_break(Some(k)) {
            // Another node between the closer and the link leaves case eight to the rounds.
            scan = NoteScan::default();
        }
    }
    scan.flush(found);
}

/// C2-W-075: a reference written as it was authored keeps its caret as spelled, so only a bare one takes case eight.
pub(super) fn bare_authored_caret(w: &Writer<'_>, link: V<'_>) -> bool {
    w.recorded_raw(link)
        .is_none_or(|raw| raw.starts_with(grammar::NOTE_REF))
}

/// The text notes that `scan_text_note_closers` reads. With its closers escaped a note stays open, so each `]` at its own
/// depth closes it early, also behind the caret link.
#[derive(Default)]
struct NoteScan<'t> {
    /// The brackets open now, true for that of a `^[`.
    open: Vec<bool>,
    closers: Vec<(N<'t>, usize)>,
    /// The last note has not closed yet, so a `^[` in it is an ordinary bracket (C2-I-089).
    inside: bool,
    /// A caret link stands behind the notes, so they stay pending.
    kept: bool,
}

impl<'t> NoteScan<'t> {
    fn text(&mut self, node: N<'t>, found: &mut Vec<(N<'t>, usize)>) {
        let b = text(node).as_bytes();
        for (at, &byte) in b.iter().enumerate() {
            match byte {
                byte::LBRACKET => {
                    let note = !self.inside
                        && at.checked_sub(1).and_then(|k| b.get(k)) == Some(&byte::CARET);
                    if note && self.kept {
                        self.flush(found);
                    }
                    if note || !self.open.is_empty() {
                        self.open.push(note);
                        self.inside |= note;
                    }
                }
                byte::RBRACKET => match self.open.last() {
                    Some(true) => {
                        self.closers.push((node, at));
                        self.inside = false;
                    }
                    Some(false) => {
                        self.open.pop();
                    }
                    None => {}
                },
                _ => {}
            }
        }
    }

    /// At the first caret link: moves the early closers before it to `found`. False where no note closed early.
    fn keep(&mut self, found: &mut Vec<(N<'t>, usize)>) -> bool {
        if self.kept {
            return false;
        }
        self.kept = !self.closers.is_empty();
        found.append(&mut self.closers);
        self.kept
    }

    /// The closers behind the caret link end the outermost note only where each pending note has one.
    fn flush(&mut self, found: &mut Vec<(N<'t>, usize)>) {
        let notes = self.open.iter().filter(|note| **note).count();
        if self.kept && self.closers.len() >= notes {
            found.append(&mut self.closers);
        }
        *self = Self::default();
    }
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
