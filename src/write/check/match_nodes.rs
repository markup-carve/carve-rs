//! Matching read-back text and nodes against the written ones.

use super::super::attrs::{BlockParts, brace_block};
use super::super::inline::{IN_CELL, spelled_end, write_inlines};
use super::super::node::{
    N, children, dash_width, for_each_slot, has, id, result_fields, s, same_type, span, text,
};
use super::super::stage_b::joined_head;
use super::super::state::Writer;
use super::line_ends::step_over_line_end;
use super::{
    Check, Cursor, RepairProcedure, after_text_node, compare_inline, construct_start,
    differing_field, ended_early, escape_at, escape_opener, is_compared, is_escaped, mark,
    match_characters, parse_ends_in_text, reads_into_closer, repair_comment_closer, repairs_inside,
    respell, same_value, stage_b_table, text_at,
};
use crate::ast::NodeKind;
use crate::hash::AddrMap;
use crate::view::{Arr, V};
use crate::write::grammar::{self, byte, ch};
use crate::write::node::kind;

/// Whether the text `a` holds the spelling of `e` from `offset` on: `e` did not form, and the content around it did
/// not end there.
pub(super) fn holds_spelling<'t>(
    w: &mut Writer<'t>,
    c: &Check<'t>,
    e: N<'t>,
    a: Option<V<'_>>,
    offset: usize,
) -> bool {
    let Some(a) = a.filter(|a| kind(*a) == NodeKind::Text) else {
        return false;
    };
    let written = write_inlines(w, &[e], c.flags);
    let mut spelled = String::with_capacity(written.len());
    let mut chars = written.chars();
    while let Some(ch) = chars.next() {
        match ch {
            '\\' => spelled.push(chars.next().unwrap_or('\\')),
            _ => spelled.push(ch),
        }
    }
    text(a)
        .get(offset..)
        .is_some_and(|rest| rest.starts_with(spelled.as_str()))
}

pub(super) fn match_text<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    e: N<'t>,
    es: &[N<'t>],
    as_: Arr<'_>,
    at: &mut Cursor,
    owner: N<'t>,
) -> bool {
    if step_over_line_end(c, (e, es), as_, at, owner) {
        return true;
    }
    let Some(a) = as_.get(at.j) else {
        return parse_ends_in_text(w, c, es, at, owner);
    };
    if follows_repair(c, es, at) {
        return false;
    }
    if kind(a) != NodeKind::Text {
        return skip_construct(w, c, e, es, a, at, owner);
    }
    let aligned = at.vi == 0 && at.aj == 0 && at.anchor == Some(at.i);
    if aligned && lost_joined_field(w, e, a, es.get(at.i + 1).copied()) {
        c.losses.push((e, None));
    }
    if !c.losses.is_empty() && !can_name_follower_loss(c, e, a, es, as_, owner, aligned) {
        report_field_behind_loss(c, e, a);
    }
    if !match_characters(w, c, e, a, at, es, owner) {
        return false;
    }
    report_matched_text_field(
        w,
        c,
        MatchedText {
            e,
            a,
            owner,
            aligned,
        },
        es,
        as_,
        at,
    );
    at.vi < text(e).len() || after_text_node(w, c, es, as_, at, owner, aligned)
}

/// Whether the bracketed node before `at` holds a repair, which can change the parse of this follower, including whether it
/// appears to open a construct.
fn follows_repair(c: &Check<'_>, es: &[N<'_>], at: &Cursor) -> bool {
    at.vi == 0
        && at.aj == 0
        && (at.i.checked_sub(1).and_then(|i| es.get(i)))
            .is_some_and(|prev| grammar::bracket_barrier(kind(*prev)) && repairs_inside(c, *prev))
}

/// A flattened wrapper can extend a text run, but it does not account
/// for an independent field missing from the prefix (C2-A-040).
fn lost_joined_field(w: &Writer<'_>, e: N<'_>, a: V<'_>, next: Option<N<'_>>) -> bool {
    !w.lost_content.is_empty()
        && next.is_some_and(|node| w.lost_content.contains_key(&id(node)))
        && text(a).len() > text(e).len()
        && text(a).starts_with(text(e))
        && !super::super::node::joinable_texts(e, a)
}

fn can_name_follower_loss<'t>(
    c: &mut Check<'t>,
    e: N<'t>,
    a: V<'_>,
    es: &[N<'t>],
    read: Arr<'_>,
    owner: N<'t>,
    aligned: bool,
) -> bool {
    if !aligned {
        return false;
    }
    let suffix = brace_block(
        e,
        &BlockParts {
            pipes: c.flags & IN_CELL != 0,
            ..BlockParts::default()
        },
    );
    let exact = text(a) == text(e);
    let absorbed = !suffix.is_empty() && text(a).strip_prefix(text(e)) == Some(suffix.as_str());
    (exact || absorbed) && intact_inline_structure(c, owner, es, read)
}

fn report_field_behind_loss<'t>(c: &mut Check<'t>, e: N<'t>, a: V<'_>) {
    if c.losses.is_empty() {
        return;
    }
    // A prior lost node does not license a later field to disappear silently.
    for name in ["lang", "dir", "metadata", "attrs", "data"] {
        if is_compared(c, e, result_fields(e), name)
            && e.get(name).is_some()
            && a.get(name).is_none()
        {
            c.losses.push((e, Some(String::new())));
            break;
        }
    }
}

#[derive(Clone, Copy)]
struct MatchedText<'t, 'a> {
    e: N<'t>,
    a: V<'a>,
    owner: N<'t>,
    aligned: bool,
}

fn report_matched_text_field<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    matched: MatchedText<'t, '_>,
    es: &[N<'t>],
    read: Arr<'_>,
    at: &Cursor,
) {
    let MatchedText {
        e,
        a,
        owner,
        aligned,
    } = matched;
    let has_fields = ["lang", "dir", "metadata", "attrs", "data", "id"]
        .iter()
        .any(|name| e.get(name).is_some());
    if aligned
        && has_fields
        && at.vi == text(e).len()
        && at.aj == 0
        && let Some(field) = super::differing_field(w, c, e, a)
        && intact_inline_structure(c, owner, es, read)
    {
        c.losses.push((e, Some(field)));
    }
}

/// A field mismatch is local only while the inline nodes keep their slots.
pub(super) fn intact_inline_structure(
    c: &mut Check<'_>,
    owner: N<'_>,
    expected: &[N<'_>],
    read: Arr<'_>,
) -> bool {
    let key = (
        id(owner),
        expected.first().map_or(0, |node| id(*node)),
        expected.len(),
        read.get(0).map_or(0, id),
        read.len(),
    );
    if let Some(&same) = c.inline_structure.get(&key) {
        return same;
    }
    let nodes = &mut c.node_structure;
    let same = expected.len() == read.len()
        && expected
            .iter()
            .zip(read)
            .all(|(&node, other)| same_node_structure(nodes, node, other));
    c.inline_structure.insert(key, same);
    same
}

/// The answers for the pairs of nodes asked so far: every level of a nest asks for the whole nest below it.
pub(super) type NodeStructure = AddrMap<(usize, usize), bool>;

fn same_node_structure(known: &mut NodeStructure, expected: N<'_>, read: V<'_>) -> bool {
    if !same_type(expected, read) {
        return false;
    }
    if matches!(kind(expected), NodeKind::Text | NodeKind::SoftBreak) {
        return true;
    }
    let key = (id(expected), id(read));
    if let Some(&same) = known.get(&key) {
        return same;
    }
    let same = same_slots(known, expected, read);
    known.insert(key, same);
    same
}

fn same_slots(known: &mut NodeStructure, expected: N<'_>, read: V<'_>) -> bool {
    let mut slots = std::collections::HashMap::new();
    for_each_slot(read, false, &mut |nodes, path, _| {
        slots.insert(path.to_string(), nodes);
    });
    let mut same = true;
    for_each_slot(expected, false, &mut |nodes, path, _| {
        same = same
            && slots.remove(path).is_some_and(|other| {
                nodes.len() == other.len()
                    && nodes
                        .iter()
                        .zip(other)
                        .all(|(node, read)| same_node_structure(known, node, read))
            });
    });
    same && slots.is_empty()
}

pub(super) fn step_over<'t>(
    w: &mut Writer<'t>,
    c: &Check<'t>,
    es: &[N<'t>],
    as_: Arr<'_>,
    at: &mut Cursor,
) -> bool {
    let Some(&e) = es.get(at.i) else { return false };
    let spelled = write_inlines(w, &[e], c.flags);
    let Some(a) = as_.get(at.j).filter(|a| kind(a) == NodeKind::Text) else {
        return false;
    };
    if spelled.contains('\\')
        || !text(a)
            .get(at.aj..)
            .is_some_and(|r| r.starts_with(spelled.as_str()))
    {
        return false;
    }
    at.aj += spelled.len();
    if at.aj == text(a).len() {
        at.j += 1;
        at.aj = 0;
    }
    at.i += 1;
    true
}

pub(super) fn comparison_behind_quote(
    prior: Option<V<'_>>,
    before: Option<V<'_>>,
    t: V<'_>,
    at: usize,
    parsed: V<'_>,
) -> bool {
    let neighbor = prior
        .filter(|p| kind(p) == NodeKind::Text)
        .and_then(|p| text(p).as_bytes().last().copied());
    let b = text(t).as_bytes();
    before.is_some_and(|x| {
        kind(x) == NodeKind::SmartPunctuation
            && matches!(
                s(x, "kind"),
                Some("right_single_quote" | "right_double_quote")
            )
    }) && neighbor.is_some_and(|b| grammar::QUOTE_RETRY.has(b))
        && kind(parsed) == NodeKind::SmartPunctuation
        && s(parsed, "kind").is_some_and(grammar::comparison_kind)
        && grammar::comparison(b, at)
}

pub(super) fn skip_construct<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    e: N<'t>,
    es: &[N<'t>],
    a: V<'_>,
    at: &mut Cursor,
    owner: N<'t>,
) -> bool {
    // C2-W-125: behind a content that ended early, the parse can open a construct on the markup of the tree.
    if c.cut {
        return false;
    }
    let prior = at.i.checked_sub(2).and_then(|p| es.get(p)).copied();
    let before = at.i.checked_sub(1).and_then(|p| es.get(p)).copied();
    let quoted = comparison_behind_quote(prior, before, e, at.vi, a);
    let placed = c.escapes.len();
    if quoted {
        escape_at(w, c, e, at.vi + 1);
    } else {
        escape_opener(w, c, e, es, at.i, at.vi, a);
        let read_on: Vec<(usize, usize)> = c
            .escapes
            .get(placed..)
            .unwrap_or(&[])
            .iter()
            .filter(|&&(n, k)| reads_into_closer(owner, n, k))
            .map(|&(n, k)| (id(n), k))
            .collect();
        // As in `escape_reading_brace`, the parse behind the read-on content is not compared.
        c.cut |= !read_on.is_empty();
        c.closers.extend(read_on.iter().copied());
        c.read_on.extend(read_on);
    }
    let placed = c.escapes.get(placed..).unwrap_or(&[]).to_vec();
    c.constructs.extend(placed);
    let Some((start, end)) = span(a) else {
        return false;
    };
    let from = construct_start(e, es, at, a, owner);
    let spelled = spelled_end(w, e, from, end - start, c.flags);
    let Some(stop) = spelled else {
        return false;
    };
    at.vi = stop;
    at.j += 1;
    if at.vi == text(e).len() {
        at.i += 1;
        at.vi = 0;
    }
    true
}

pub(super) fn reads_on(node: V<'_>, next: V<'_>) -> bool {
    match kind(node) {
        NodeKind::Link | NodeKind::Image => {
            !has(node, "attrs")
                && s(node, "refForm") == Some("shortcut")
                && text(next).starts_with([ch::LPAREN, ch::LBRACKET])
        }
        NodeKind::Mention | NodeKind::Tag => !has(node, "attrs") && continues_name(text(next)),
        _ => grammar::trailing_code_run(node) && text(next).starts_with(ch::TICK),
    }
}

/// C2-I-092: a name character, a dot, a word character or a mark behind a name makes it longer or unformed.
fn continues_name(value: &str) -> bool {
    value.chars().next().is_some_and(|c| {
        if c.is_ascii() {
            grammar::SIGIL_CONTINUATION.has(c as u8)
        } else {
            crate::chars::is_word_or_mark(c)
        }
    })
}

pub(super) fn move_sigil_escape<'t>(w: &Writer<'t>, c: &mut Check<'t>, next: N<'t>) -> bool {
    let b = text(next).as_bytes();
    if b.first() != Some(&byte::EXTENSION) || !is_escaped(w, c, next, 0) {
        return false;
    }
    let mut bracket = 1;
    while b
        .get(bracket)
        .is_some_and(|&x| grammar::EXTENSION_REST.has(x))
    {
        bracket += 1;
    }
    if bracket == 1
        || b.get(bracket) != Some(&byte::EXTENSION_BRACKET)
        || is_escaped(w, c, next, bracket)
    {
        return false;
    }
    c.retracted.push((next, 0));
    mark(c, next, 0, false);
    escape_at(w, c, next, bracket)
}

pub(super) fn escape_comparison<'t>(w: &Writer<'t>, c: &mut Check<'t>, next: N<'t>) -> bool {
    let b = text(next).as_bytes();
    grammar::comparison(b, 0) && escape_at(w, c, next, 1)
}

pub(super) fn reads_neighbor<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    e: N<'t>,
    es: &[N<'t>],
    i: usize,
    a: V<'_>,
) -> bool {
    let next = text_at(es, i + 1);
    if let Some(n) = next {
        let differ = match e.get("attrs") {
            Some(v) => !same_value(v, a.get("attrs")),
            None => a.get("attrs").is_some(),
        };
        if differ && text(n).starts_with(ch::LBRACE) {
            return escape_at(w, c, n, 0);
        }
        if reads_on(e, n) && differing_field(w, c, e, a).is_some() {
            return escape_lengthener(w, c, n);
        }
    }
    if kind(e) != NodeKind::SmartPunctuation
        || kind(a) != NodeKind::SmartPunctuation
        || (s(e, "kind") == s(a, "kind") && s(e, "source") == s(a, "source"))
    {
        return false;
    }
    if let Some(n) = next
        && (move_sigil_escape(w, c, n) || escape_comparison(w, c, n) || escape_at(w, c, n, 0))
    {
        return true;
    }
    let before = i.checked_sub(1).and_then(|p| text_at(es, p));
    before.is_some_and(|b| escape_at(w, c, b, text(b).len().saturating_sub(1)))
}

/// C2-W-117: the text `next` reads as the language of `e`. The spelling of that text as a whole needs a group without
/// a loss, so beside one its brace takes the backslash here.
fn escape_language<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    (e, next): (N<'t>, Option<N<'t>>),
    a: V<'_>,
    losses: usize,
) {
    let Some(next) = next.filter(|next| text(*next).starts_with(ch::LBRACE)) else {
        return;
    };
    if s(e, "lang") == s(a, "lang") {
        return;
    }
    let mut found = c.losses.iter().skip(losses);
    let own =
        found.position(|(node, field)| id(*node) == id(e) && field.as_deref() == Some("lang"));
    let is_beside_loss = w.sp.losses.len() > w.settlement.losses_above
        || c.losses.len() > usize::from(own.is_some());
    if is_beside_loss
        && escape_at(w, c, next, 0)
        && let Some(own) = own
    {
        c.losses.remove(losses + own);
    }
}

/// C2-W-125 case six: the backslash of a character that lengthens the node before it gives no kind (C2-W-088).
pub(super) fn escape_lengthener<'t>(w: &Writer<'t>, c: &mut Check<'t>, n: N<'t>) -> bool {
    let placed = escape_at(w, c, n, 0);
    if placed {
        c.own_escapes.insert((id(n), 0));
    }
    placed
}

pub(super) fn is_lost_code(w: &Writer<'_>, node: Option<V<'_>>) -> bool {
    node.is_some_and(|n| kind(n) == NodeKind::Code && w.is_lost(n))
}

pub(super) fn match_node<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    e: N<'t>,
    es: &[N<'t>],
    as_: Arr<'_>,
    at: &mut Cursor,
    owner: N<'t>,
) -> bool {
    let Some(a) = as_.get(at.j) else {
        ended_early(w, c, es, at.i, owner);
        return false;
    };
    if !same_type(a, e) || at.aj > 0 {
        // C2-W-125: behind a content that ended early the parse reads its neighbors otherwise, which no respelling repairs.
        if c.cut {
            return false;
        }
        return pass_unformed(w, c, es, as_, at);
    }
    if is_lost_code(w, es.get(at.i + 1).copied()) {
        at.i += 1;
        while is_lost_code(w, es.get(at.i).copied()) {
            at.i += 1;
        }
        at.j += 1;
        return true;
    }
    if repair_dash_run(w, c, es, as_, at, owner) {
        return true;
    }
    if reads_neighbor(w, c, e, es, at.i, a) {
        return false;
    }
    repair_comment_closer(w, c, es, at.i, e, a);
    let outer = std::mem::take(&mut c.cut);
    let asked = c.changes();
    let losses = c.losses.len();
    compare_inline(w, c, e, a);
    escape_language(w, c, (e, text_at(es, at.i + 1)), a, losses);
    // C2-W-125: a content that read on or ended early was repaired inside; behind it the parse is read again next round.
    if c.changes() > asked && read_on_or_ended_early(w, c, e, a) {
        c.cut = true;
    }
    c.cut |= outer;
    at.i += 1;
    at.j += 1;
    true
}

/// Goes on behind the node `es[at.i]`, which the parse holds as text: with a repair of it, or with its loss.
pub(super) fn pass_unformed<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    es: &[N<'t>],
    as_: Arr<'_>,
    at: &mut Cursor,
) -> bool {
    let run = es.iter().skip(at.i);
    let code = run.take_while(|n| kind(**n) == NodeKind::Code).count();
    if es.get(at.i).is_some_and(|&n| w.is_lost(n)) {
        let is_passed = step_over(w, c, es, as_, at);
        if is_passed || code == 0 {
            return is_passed;
        }
    }
    if let Some(end) = joined_head_run(w, c, es, at.i) {
        // The backslash before the run restores it (C2-W-090), so no trial escapes the text behind it.
        for i in at.i..end {
            stage_b_table::repair(w, c, es, i);
        }
        let run = es.get(at.i..end).unwrap_or_default();
        c.losses.extend(run.iter().map(|&n| (n, None)));
        return run.iter().all(|_| step_over(w, c, es, as_, at));
    }
    let losses = c.losses.len();
    c.attribute_text.look(as_.get(at.j), at.aj);
    // Joined code spans take a suffix from the text behind the last one (C2-W-112).
    let asked = at.i + code.saturating_sub(1);
    // A confirmed loss may still be followed by another node in the same parsed text.
    let missing = es.get(asked).map(|n| kind(*n));
    let beside = missing
        .filter(|kind| matches!(kind, NodeKind::Emphasis | NodeKind::Strong))
        .is_some_and(|pair| at.is_beside_construct(as_, pair));
    (respell(w, c, es, asked, beside) || c.losses.len() > losses) && step_over(w, c, es, as_, at)
}

/// The end of the run of the sign `es[i]` where the bare text before it joins that run.
fn joined_head_run(w: &mut Writer<'_>, c: &Check<'_>, es: &[N<'_>], i: usize) -> Option<usize> {
    if c.procedure != RepairProcedure::StageB || kind(*es.get(i)?) != NodeKind::SmartPunctuation {
        return None;
    }
    let before = text_at(es, i.checked_sub(1)?)?;
    let last = text(before).len().checked_sub(1)?;
    if is_escaped(w, c, before, last) {
        return None;
    }
    let signs = es.get(i..).unwrap_or_default().iter().copied();
    joined_head(w, text(before), signs).map(|count| i + count)
}

/// Whether the parse node `a` spans other bytes than the spelling of `e` it was read from, on one line, where `e` is
/// a bracketed node or a pair that ends in its own opener.
fn read_on_or_ended_early<'t>(w: &mut Writer<'t>, c: &Check<'t>, e: N<'t>, a: V<'_>) -> bool {
    if !grammar::bracket_barrier(kind(e)) && !super::match_chars::ends_in_own_opener(e) {
        return false;
    }
    let Some((start, end)) = span(a) else {
        return false;
    };
    // The spelling of a link with a line break in its own text holds that line ending: no need to write it.
    if kind(e) == NodeKind::Link
        && c.flags & IN_CELL == 0
        && w.recorded_raw(e).is_none()
        && children(e).iter().any(|n| kind(n) == NodeKind::SoftBreak)
    {
        return false;
    }
    let own = write_inlines(w, &[e], c.flags);
    !own.contains('\n') && end - start != own.len()
}

#[derive(Default)]
struct DashRun {
    count: usize,
    width: usize,
}

impl DashRun {
    fn read<'a>(nodes: impl Iterator<Item = V<'a>>, max_width: usize) -> Self {
        let mut run = Self::default();
        for width in nodes.map_while(dash_width) {
            run.count += 1;
            run.width += width;
            // Several tree runs can share one parsed run. Never rescan its entire suffix.
            if run.width > max_width {
                break;
            }
        }
        run
    }
}

/// C2-W-125 case four. A text hyphen can regroup the entire run into more or fewer dashes.
fn repair_dash_run<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    es: &[N<'t>],
    parsed: Arr<'_>,
    at: &mut Cursor,
    owner: N<'t>,
) -> bool {
    if !at.starts_dash_run(es, parsed) {
        return false;
    }
    let tree = DashRun::read(es.iter().skip(at.i).copied(), usize::MAX);
    let Some(tail) = text_at(es, at.i + tree.count) else {
        return false;
    };
    if !text(tail).starts_with(ch::HYPHEN) {
        return false;
    }
    let actual = DashRun::read(
        (at.j..parsed.len()).filter_map(|j| parsed.get(j)),
        tree.width + 1,
    );
    if actual.width != tree.width + 1 || !escape_at(w, c, tail, 0) {
        return false;
    }
    at.j += actual.count;
    if tree.count > 1
        && actual.count <= tree.count
        && at.j == parsed.len()
        && matches!(kind(owner), NodeKind::Emphasis | NodeKind::Strong)
        && super::has_other_form(w, c, owner)
    {
        super::change_form(c, owner);
    }
    at.i += tree.count;
    if text(tail).len() == 1 {
        at.i += 1;
    } else {
        at.vi = 1;
    }
    true
}

impl Cursor {
    fn starts_dash_run(&self, es: &[N<'_>], parsed: Arr<'_>) -> bool {
        if es.get(self.i).copied().and_then(dash_width).is_none() {
            return false;
        }
        let previous = self.i.checked_sub(1).and_then(|i| es.get(i)).copied();
        let other = self.j.checked_sub(1).and_then(|j| parsed.get(j));
        previous.and_then(dash_width).is_none() || other.and_then(dash_width).is_none()
    }
}
