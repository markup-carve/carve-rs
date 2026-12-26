//! Comparing written and read-back inlines and blocks.

use super::super::inline::{
    IN_CELL, empty_wrapper, holds_nothing, is_blank_text, text_suffix, write_inlines,
};
use super::super::node::{
    N, caption, children, descendants, has, id, is_break, is_inline_parent, pos_field,
    result_fields, same_type, text, title, written_inlines,
};
use super::super::read_form::blank_lines_with;
use super::super::state::Writer;
use super::cell_spaces::{skip_line_start, step_over_commented_break};
use super::match_chars::ends_in_blanks;
use super::placed_lines::resume_by_place;
use super::read_blocks::is_lost_without_trace;
use super::unheld::written_children;
use super::{
    Check, Cursor, RepairProcedure, RoundKind, change_form, compare_blocks, compare_inlines,
    content_flags, differing_field, drop_lost_content, ends_line_with_cr, escape_at,
    escape_line_start, field_differs, has_other_form, is_blank, is_compared, lone_brackets,
    lose_value, match_node, match_text, past_blanks, refs, report_unheld, resync, resync_next_line,
    resync_repeated_line, scan_lone_brackets, set_anchor, stage_b_table, step_over_lost_text,
};
use crate::ast::NodeKind;
use crate::view::{Arr, V};
use crate::write::code_value::join_blank_lines;
use crate::write::grammar::{self, byte, ch};
use crate::write::node::kind;
use std::borrow::Cow;

/// C2-A-175, C2-X-023: a lost ruby, small caps or extension, which the writer writes as its content, or a pair without
/// content, which it writes as nothing (C2-W-116).
pub fn has_no_spelling(w: &Writer<'_>, node: V<'_>) -> bool {
    let content_alone = match kind(node) {
        NodeKind::Ruby | NodeKind::SmallCaps => true,
        NodeKind::InlineExtension => w.sources.gives_fallback(node),
        _ => empty_wrapper(node),
    };
    content_alone && w.sp.lost.contains(id(node))
}

/// `es` with each lost ruby, small caps or extension replaced by its content in written order, nested ones too.
pub(in crate::write) fn with_lost_content<'t>(w: &mut Writer<'t>, es: &[N<'t>]) -> Vec<N<'t>> {
    let mut out = Vec::new();
    for &node in es {
        if !has_no_spelling(w, node) {
            out.push(node);
            continue;
        }
        // C2-W-117: the loss of a pair without content covers what it holds.
        if !holds_nothing(node) {
            let content = lost_content(w, node);
            out.extend(with_lost_content(w, &content));
        }
    }
    out
}

pub(super) fn lost_content<'t>(w: &mut Writer<'t>, node: N<'t>) -> Vec<N<'t>> {
    if kind(node) != NodeKind::Ruby {
        return refs(super::super::node::list(node, "fallback").unwrap_or_else(|| children(node)));
    }
    let mut out = Vec::new();
    for pair in super::super::node::list(node, "pairs").unwrap_or_else(Arr::empty) {
        out.extend(
            super::super::node::list(pair, "base")
                .unwrap_or_else(Arr::empty)
                .iter(),
        );
        out.push(pair_mark(w, pair, "("));
        out.extend(
            super::super::node::list(pair, "annotation")
                .unwrap_or_else(Arr::empty)
                .iter(),
        );
        out.push(pair_mark(w, pair, ")"));
    }
    out
}

/// C2-A-175: `tree` with each lost ruby or small caps replaced by what its spelling reads as, or `None` where it
/// holds none. Such a node never reads back as itself, so a trial is judged on the tree it can give.
pub(super) fn pair_mark<'t>(w: &mut Writer<'t>, pair: N<'t>, mark: &str) -> N<'t> {
    let node = w.stand_in(pair, "ruby", mark);
    w.lost_content.insert(id(node), NodeKind::RubyPair);
    node
}

/// Where the comparison of `es` starts: the parse holds no text for a task box and the blanks behind it.
pub(super) fn behind_box(c: &Check<'_>, es: &[N<'_>]) -> Cursor {
    let mut at = Cursor {
        seeks_places: c.places.is_some(),
        ..Cursor::default()
    };
    if c.boxed.is_none() || es.first().map(|n| id(*n)) != c.boxed {
        return at;
    }
    let mut left = "[x]".len();
    while let Some(node) = es.get(at.i).filter(|n| kind(**n) == NodeKind::Text) {
        let value = text(*node).as_bytes();
        let mut end = left.min(value.len());
        left -= end;
        while left == 0 && is_blank(value.get(end)) {
            end += 1;
        }
        if end < value.len() {
            at.vi = end;
            break;
        }
        at.i += 1;
    }
    at
}

/// Moves the cursor behind a difference to where the run and its parse can be compared again; false where there is
/// no such place. C2-W-125: behind a content that ended early a difference asks for nothing in this run. A
/// repeated sign round asks again where they align, so that one round repairs every place (C2-W-088, carve#7899).
fn resume_behind<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    es: &[N<'t>],
    as_: Arr<'_>,
    at: &mut Cursor,
) -> bool {
    let resumed = step_over_commented_break(c, es, as_, at)
        || at.seeks_places && step_over_lost_text(es, as_, at)
        || resume_by_place(c, es, as_, at)
        || resync(w, c, es, as_, at)
        || step_over_lost_text(es, as_, at)
        || c.round == RoundKind::Repeated && resync_repeated_line(w, c.flags, es, as_, at)
        || resync_next_line(w, c, es, as_, at);
    if resumed && c.round == RoundKind::Repeated {
        c.cut = false;
    }
    resumed
}

pub(super) fn compare_written<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    es: &[N<'t>],
    as_: Arr<'_>,
    owner: N<'t>,
) {
    let outer = c.owner.replace(owner);
    // The lists below this one have their own.
    let outer_scan = c.note_scan.take();
    let mut at = behind_box(c, es);
    let mut done = false;
    let unread_before = c.unread.len();
    while at.i < es.len() && !ends_in_blanks(c, (es, as_), &at, owner, unread_before) {
        skip_line_start(w, c, es, as_, (&mut at, owner));
        // Behind a content that ended early both cursors can stand at a node start without standing at the same byte.
        if !(c.round == RoundKind::Repeated && c.cut) {
            set_anchor(es, as_, &mut at);
        }
        let Some(&e) = es.get(at.i) else { break };
        let more = if kind(e) == NodeKind::Text {
            match_text(w, c, e, es, as_, &mut at, owner)
        } else {
            match_node(w, c, e, es, as_, &mut at, owner)
        };
        if !more && !resume_behind(w, c, es, as_, &mut at) {
            if c.stop_node.is_none() {
                c.stop_node = Some(e);
            }
            done = true;
            break;
        }
    }
    if !done && at.j < as_.len() {
        // C2-W-005, C2-W-069: the content read on past its end, as its closer paired later.
        // The paired node takes its braced form in every round, including kind rounds.
        if matches!(kind(owner), NodeKind::Emphasis | NodeKind::Strong)
            && has_other_form(w, c, owner)
        {
            change_form(c, owner);
        } else {
            c.losses.push((owner, None));
        }
    }
    c.owner = outer;
    c.note_scan = outer_scan;
}

pub(super) fn compare_raw<'t>(w: &mut Writer<'t>, c: &mut Check<'t>, e: N<'t>, a: V<'_>) {
    let mut probe = Check {
        flags: c.flags,
        identity_v1: c.identity_v1,
        ..Check::default()
    };
    compare_fields(w, &mut probe, e, a);
    if has(e, "children") {
        compare_inlines(w, &mut probe, &refs(children(e)), children(a), e);
    }
    let differs = probe.changes() + probe.losses.len() > 0;
    if differs && c.changes() == 0 {
        change_form(c, e);
    } else if differs {
        c.misaligned = true;
    }
}

/// The names of all fields in which `e` and `a` differ, those of `e` first.
fn differing_fields(w: &Writer<'_>, c: &Check<'_>, e: V<'_>, a: V<'_>) -> Vec<String> {
    let Some(first) = differing_field(w, c, e, a) else {
        return Vec::new();
    };
    let (ef, af) = (result_fields(e), result_fields(a));
    let mut names = Vec::new();
    e.each(&mut |name, field| {
        if is_compared(c, e, ef, name) && field_differs(w, e, name, field, a.get(name)) {
            names.push(name.to_string());
        }
    });
    a.each(&mut |name, _| {
        if e.get(name).is_none() && is_compared(c, a, af, name) {
            names.push(name.to_string());
        }
    });
    names.retain(|name| !super::super::node::is_unset_field(e, a, name));
    if names.is_empty() {
        names.push(first);
    }
    names
}

pub(super) fn compare_fields<'t>(w: &Writer<'t>, c: &mut Check<'t>, e: N<'t>, a: V<'_>) {
    for field in differing_fields(w, c, e, a) {
        c.losses.push((e, Some(field)));
    }
}

/// C2-W-117: the block `e` lost a field already, which hides none of its other fields. Its content is not compared again.
fn compare_other_fields<'t>(w: &Writer<'t>, c: &mut Check<'t>, e: N<'t>, a: V<'_>) {
    if !same_type(e, a) || w.sp.lost.contains_place(id(e), None) {
        return;
    }
    for field in differing_fields(w, c, e, a) {
        if !w.sp.lost.contains_place(id(e), Some(&field)) {
            c.losses.push((e, Some(field)));
        }
    }
}

/// C2-X-023, C2-W-117: whether the source of the extension `e` reads as `a`. A field of `e` it cannot spell is lost alone.
fn compare_source<'t>(w: &Writer<'t>, c: &mut Check<'t>, e: N<'t>, a: V<'_>) -> bool {
    use super::super::extension::{core_of_source, is_read_back_claimed};
    let Some(core) = core_of_source(w, e, a) else {
        return is_read_back_claimed(w, e, a);
    };
    // A field that only `a` has, or another language, comes from the text behind the source, which takes the escape.
    let mut fields = differing_fields(w, c, V::Json(&core), a);
    fields.retain(|field| has(e, field) && (field != "lang" || !has(a, field)));
    c.losses
        .extend(fields.into_iter().map(|field| (e, Some(field))));
    true
}

pub(super) fn compare_inline<'t>(w: &mut Writer<'t>, c: &mut Check<'t>, e: N<'t>, a: V<'_>) {
    if compare_source(w, c, e, a) {
        return;
    }
    if has(e, "key") && has_other_form(w, c, e) {
        compare_raw(w, c, e, a);
        return;
    }
    if let Some(loss) = super::super::host_claims::lost_in_slot(w, e, a) {
        c.losses.push(loss);
        return;
    }
    compare_fields(w, c, e, a);
    if !has(e, "children") {
        return;
    }
    if takes_lone_brackets(w, c, e, a) {
        let lone = lone_brackets(w, c, e);
        if !lone.is_empty() {
            // C2-W-125: a lone `[` that opened a bracket construct in the parse still reports its kind (C2-W-088).
            let opened =
                c.procedure == RepairProcedure::StageB && stage_b_table::opens_first_bracket(e, a);
            for (n, at, nested) in lone {
                if opened && at == 0 && children(e).first().is_some_and(|f| id(f) == id(n)) {
                    c.constructs.push((n, at));
                    c.lone_kinds.insert((id(n), at));
                    continue;
                }
                c.closers.insert((id(n), at));
                // A `]` inside a mark ended the note inside that mark: a closer, it gives no kind (C2-W-088).
                if nested && text(n).as_bytes().get(at) == Some(&byte::RBRACKET) {
                    c.trials.push((n, at));
                }
            }
            return;
        }
    }
    let outer = c.flags;
    c.flags = content_flags(c, e);
    compare_inlines(w, c, &refs(children(e)), children(a), e);
    c.flags = outer;
}

/// A bracketed node whose content does not read back repairs its lone brackets before its content is compared.
pub(super) fn takes_lone_brackets(w: &Writer<'_>, c: &Check<'_>, e: N<'_>, a: V<'_>) -> bool {
    grammar::non_link_barrier(kind(e))
        && !super::super::node::trees_equal(e, a)
        && !reads_extra_bracket_construct(w, c, e, a)
}

/// C2-W-088: the parsed note content holds a bracket construct the tree's lacks, and every lone bracket is a `[` in
/// the note's own text: the content comparison reports that opener, not a kindless C2-W-125 closer (carve#7539).
pub(super) fn reads_extra_bracket_construct(
    w: &Writer<'_>,
    c: &Check<'_>,
    e: N<'_>,
    a: V<'_>,
) -> bool {
    fn count(node: V<'_>) -> usize {
        let mut pending: Vec<V<'_>> = children(node).iter().collect();
        let mut total = 0;
        while let Some(n) = pending.pop() {
            if grammar::bracket_construct(kind(n)) {
                total += 1;
            }
            pending.extend(children(n).iter());
        }
        total
    }
    grammar::non_link_barrier(kind(e))
        && count(a) > count(e)
        && scan_lone_brackets(w, c, e)
            .iter()
            .all(|&(n, at, nested)| !nested && text(n).as_bytes().get(at) == Some(&byte::LBRACKET))
}

pub(super) fn block_mismatch<'t>(w: &Writer<'t>, c: &mut Check<'t>, e: N<'t>) {
    c.misaligned = true;
    if matches!(kind(e), NodeKind::Paragraph | NodeKind::Line) && !children(e).is_empty() {
        escape_line_start(w, c, &refs(children(e)), 0, e);
    } else {
        c.losses.push((e, None));
    }
}

pub(super) fn missing_block<'t>(w: &Writer<'t>, c: &mut Check<'t>, e: N<'t>) {
    let first = if matches!(kind(e), NodeKind::Paragraph | NodeKind::Line) {
        children(e).first()
    } else {
        None
    };
    if let Some(f) = first.filter(|f| kind(f) == NodeKind::Text && ends_line_with_cr(text(f), 0)) {
        lose_value(c, f, past_blanks(text(f), 0));
        return;
    }
    if matches!(kind(e), NodeKind::Paragraph | NodeKind::Line) && !children(e).is_empty() {
        escape_line_start(w, c, &refs(children(e)), 0, e);
    } else if has_other_form(w, c, e) {
        change_form(c, e);
    } else {
        c.losses.push((e, None));
    }
}

pub(super) fn has_span_marks(table: V<'_>) -> bool {
    children(table).iter().any(|g| {
        kind(g) != NodeKind::Comment
            && children(g).iter().any(|r| {
                kind(r) == NodeKind::TableRow && children(r).iter().any(|cell| has(cell, "span"))
            })
    })
}

pub(super) fn table_rows(table: V<'_>) -> impl Iterator<Item = V<'_>> {
    children(table)
        .iter()
        .filter(|g| kind(*g) != NodeKind::Comment)
        .flat_map(|g| children(g).iter())
        .filter(|r| kind(*r) == NodeKind::TableRow)
}

pub(super) fn same_groups(e: V<'_>, a: V<'_>) -> bool {
    let (es, as_) = (children(e), children(a));
    es.len() == as_.len()
        && es
            .iter()
            .zip(as_)
            .all(|(g, o)| same_type(g, o) && children(g).len() == children(o).len())
}

/// C2-B-169, C2-B-178: a text backtick can split a header row at a pipe of a code span, which takes the row out of
/// the head. Its cells then ask for the escape. False, with nothing asked for, where they ask for none.
pub(super) fn compare_regrouped<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    e: N<'t>,
    a: V<'_>,
) -> bool {
    if same_groups(e, a) {
        return false;
    }
    let (changes, losses, misaligned) = (c.changes(), c.losses.len(), c.misaligned);
    for (row, parsed) in table_rows(e).zip(table_rows(a)) {
        compare_block(w, c, row, parsed);
    }
    if c.changes() > changes {
        return true;
    }
    c.losses.truncate(losses);
    c.misaligned = misaligned;
    false
}

/// Whether `node` is a text of blanks alone, which a title does not keep.
fn blank_text(node: V<'_>) -> bool {
    let is_blank = || text(node).bytes().all(|byte| matches!(byte, b' ' | b'\t'));
    kind(node) == NodeKind::Text && !text_suffix(node) && is_blank()
}

pub(super) fn compare_slots<'t>(w: &mut Writer<'t>, c: &mut Check<'t>, e: N<'t>, a: V<'_>) {
    match (title(e), title(a)) {
        // C2-W-040: an omitted multiline title is already lost at its field.
        (Some(t), None) if t.iter().any(|n| super::super::node::is_break(Some(n))) => {}
        // C2-W-124: the text without content is what did not read back, not the block.
        (Some(t), Some(parsed)) if parsed.is_empty() && t.iter().all(blank_text) => {
            c.losses.extend(t.iter().map(|node| {
                let is_value = !text(node).is_empty();
                (node, is_value.then(|| "value".into()))
            }));
        }
        (Some(t), parsed) => compare_inlines(w, c, &refs(t), parsed.unwrap_or_else(Arr::empty), e),
        (None, Some(_)) => c.losses.push((e, Some("title".into()))),
        (None, None) => {}
    }
    match (caption(e), caption(a)) {
        (Some(x), Some(y)) => {
            compare_block(w, c, x, y);
        }
        (Some(x), None) => c.losses.push((x, None)),
        (None, Some(_)) => c.losses.push((e, Some("caption".into()))),
        (None, None) => {}
    }
}

/// C2-W-088: an attribute line consumed by the next paragraph is a reported block opener.
/// Reporting its line kind lets the round escape every brace line of this leaf block.
pub(super) fn attribute_line(value: &str) -> bool {
    let mut end = 0;
    while let Some((block, next)) = crate::attr::parse_block(value, end) {
        if block.empty {
            break;
        }
        end = next;
    }
    end != 0 && end == value.len()
}

pub(super) fn report_consumed_attribute_line<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    e: N<'t>,
    a: V<'_>,
) -> usize {
    if kind(e) != NodeKind::Paragraph
        || kind(a) != NodeKind::Paragraph
        || has(e, "attrs")
        || !has(a, "attrs")
    {
        return 0;
    }
    let content = children(e);
    let (Some(first), Some(second)) = (content.get(0), content.get(1)) else {
        return 0;
    };
    if kind(first) != NodeKind::Text
        || kind(second) != NodeKind::SoftBreak
        || !attribute_line(text(first))
    {
        return escape_attribute_lines(w, c, e, a);
    }
    escape_line_start(w, c, &refs(content), 0, e);
    // The parse took these text and break nodes as block attributes. Compare only the
    // surviving paragraph text so an attribute key is not mistaken for an inline opener.
    let mut from = 2;
    while let (Some(first), Some(second)) = (content.get(from), content.get(from + 1)) {
        if kind(first) != NodeKind::Text
            || kind(second) != NodeKind::SoftBreak
            || !attribute_line(text(first))
        {
            break;
        }
        from += 2;
    }
    from
}

/// C2-W-088, C2-W-125: the bare parse read the leading lines of paragraph `e` as attribute lines of its parse `a`,
/// the first of them holding an inline node. On a line that holds one, the line-start brace reads on into it and
/// takes the row-one backslash, which gives no kind; the first line of plain text reports its line kind `{`.
/// Returns the number of children those lines span, which the comparison skips.
fn escape_attribute_lines<'t>(w: &mut Writer<'t>, c: &mut Check<'t>, e: N<'t>, a: V<'_>) -> usize {
    let first_line = children(a).first().and_then(|n| pos_field(n, "startLine"));
    let lines = first_line
        .zip(pos_field(a, "startLine"))
        .map_or(0, |(f, s)| f - s);
    if c.procedure != RepairProcedure::StageB || lines <= 0 {
        return 0;
    }
    let nodes = refs(children(e));
    let (mut start, mut line, mut reported) = (0, 0, false);
    for (at, &node) in nodes.iter().enumerate() {
        if line >= lines {
            break;
        }
        if !is_break(Some(node)) {
            continue;
        }
        let Some(&first) = nodes.get(start).filter(|f| kind(**f) == NodeKind::Text) else {
            return 0;
        };
        let written = write_inlines(w, nodes.get(start..at).unwrap_or_default(), c.flags);
        if !text(first).starts_with(ch::LBRACE)
            || !attribute_line(written.trim_end_matches([' ', '\t']))
        {
            return 0;
        }
        if at == start + 1 && !reported {
            escape_line_start(w, c, &nodes, start, e);
            if let Some(&last) = c.escapes.last().filter(|(n, _)| id(*n) == id(first)) {
                c.constructs.push(last);
            }
            reported = true;
        } else if escape_at(w, c, first, 0) {
            // Row one: the brace reads on into the line's inline node, which gives no kind.
            c.text_braces.insert((id(first), 0));
        }
        start = at + 1;
        line += 1;
    }
    start
}

/// C2-B-046: the parse read a task box at the start of the item `e`, which has none. The opening bracket of its text
/// takes the backslash and gives the kind `[` (C2-W-088), and the comparison of that text starts behind the box.
/// False where there is no such box.
pub(super) fn escape_task_box<'t>(w: &Writer<'t>, c: &mut Check<'t>, e: N<'t>, a: V<'_>) -> bool {
    if kind(e) != NodeKind::ListItem || has(e, "task") || !has(a, "task") {
        return false;
    }
    let lead = children(e)
        .first()
        .and_then(|block| children(block).first())
        .filter(|t| kind(*t) == NodeKind::Text && text(*t).starts_with(ch::LBRACKET));
    let Some(lead) = lead.filter(|t| escape_at(w, c, *t, 0)) else {
        return false;
    };
    c.boxed = Some(id(lead));
    c.misaligned = true;
    true
}

pub(super) fn compare_children<'t>(w: &mut Writer<'t>, c: &mut Check<'t>, e: N<'t>, a: V<'_>) {
    // C2-N-081: the children of an include are a result of its expansion, which the source does not hold.
    if kind(e) == NodeKind::Include || (kind(e) == NodeKind::Table && compare_regrouped(w, c, e, a))
    {
        return;
    }
    let inner = c.body.inside(kind(e));
    let outer = std::mem::replace(&mut c.body, inner);
    compare_blocks(w, c, children(e), children(a), e);
    c.body = outer;
}

pub(super) fn compare_block<'t>(w: &mut Writer<'t>, c: &mut Check<'t>, e: N<'t>, a: V<'_>) -> bool {
    compare_block_lines(w, c, (e, None), a)
}

/// [`compare_block`] of a block whose parse holds only the inlines `lines` of its content, where they are given.
pub(super) fn compare_block_lines<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    (e, lines): (N<'t>, Option<&[N<'t>]>),
    a: V<'_>,
) -> bool {
    if w.is_lost(e) {
        compare_other_fields(w, c, e, a);
        return true;
    }
    if compare_source(w, c, e, a) {
        return true;
    }
    if !same_type(e, a) {
        block_mismatch(w, c, e);
        return false;
    }
    let marks = c.span_marks;
    let flags = c.flags;
    if kind(e) == NodeKind::Table {
        c.span_marks = has_span_marks(e) || has_span_marks(a);
    }
    if kind(e) == NodeKind::TableCell {
        c.flags |= IN_CELL;
    }
    let consumed = report_consumed_attribute_line(w, c, e, a);
    if !escape_task_box(w, c, e, a) {
        compare_fields(w, c, e, a);
    }
    // A content that ended early in another block keeps nothing of this one from being compared.
    c.cut = false;
    if is_inline_parent(e) {
        let expected = lines.map_or_else(|| written_leaf(w, e).into(), Cow::Borrowed);
        let written = expected.get(consumed..).unwrap_or_default();
        let blank = lose_blank_cr_lines(w, c, e, written);
        let written = written.get(blank..).unwrap_or_default();
        let blank = lose_blank_lines(w, c, e, written);
        let written = written.get(blank..).unwrap_or_default();
        let written = lose_end_breaks(c, e, written);
        compare_leaf_content(w, c, e, (written, lines.map(|_| written)), a);
    } else {
        compare_children(w, c, e, a);
    }
    compare_slots(w, c, e, a);
    c.span_marks = marks;
    c.flags = flags;
    true
}

/// Compares the inlines `written` of `e` with the content of `a`. `line` holds them where they are not the content of
/// `e` as the tree has it.
pub(super) fn compare_leaf_content<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    e: N<'t>,
    (written, line): (&[N<'t>], Option<&[N<'t>]>),
    a: V<'_>,
) {
    let prior_losses = c.losses.len();
    let outer_node = c.stop_node.take();
    let outer_code = c.inline_context.unheld_code;
    let is_leaf = is_leaf_block(e);
    let stage_b = c.procedure == RepairProcedure::StageB && is_leaf;
    c.inline_context.unheld_code = stage_b && code_spans(a) > code_spans(e);
    let outer_leaf = c.inline_context.leaf.replace(kind(e));
    compare_inlines(w, c, written, children(a), e);
    drop_lost_content(w, c, prior_losses);
    // C2-W-088: Stage B reports every construct the parse holds and the tree does not; the rounds of the
    // reported escapes only keep to the comparison's own reports.
    if stage_b || w.report_behind && w.kind_escapes && is_leaf {
        let kids = line.map_or_else(|| written_children(e).into(), Cow::Borrowed);
        report_unheld(w, c, e, &kids, a);
    }
    locate_stanza_losses(c, e, prior_losses);
    c.inline_context.unheld_code = outer_code;
    c.inline_context.leaf = outer_leaf;
    c.stop_node = outer_node.or(c.stop_node);
}

/// C2-W-124: a soft break at the start of the paragraph `e` is written as a blank line, which no paragraph holds. The
/// text behind it is compared in the same round. Returns the number of children those lines span.
fn lose_blank_lines<'t>(w: &Writer<'t>, c: &mut Check<'t>, e: N<'t>, nodes: &[N<'t>]) -> usize {
    let blank = blank_lines_with(nodes, |node| is_lost_without_trace(w, node));
    if blank == 0 || kind(e) != NodeKind::Paragraph || has(e, "attrs") || has(e, "lang") {
        return 0;
    }
    let breaks = nodes.iter().take(blank).copied();
    let lost = breaks.filter(|node| kind(*node) == NodeKind::SoftBreak && !w.is_lost(*node));
    if c.procedure == RepairProcedure::StageB {
        // The blank lines are absent from the parse, so no parse equals the group.
        c.inline_context.lost_blanks = true;
        c.unread.extend(lost.map(|node| (node, None)));
    } else {
        c.losses.extend(lost.map(|node| (node, None)));
    }
    blank
}

/// The inlines of the block `e` as they are written: a node without a mark of its own gives its content. The comparison
/// of a line of a line block and of a cell takes such nodes apart itself.
pub(super) fn written_leaf<'t>(w: &mut Writer<'t>, e: N<'t>) -> Vec<N<'t>> {
    let nodes = refs(children(e));
    let keeps_wrappers = matches!(kind(e), NodeKind::Line | NodeKind::CellParagraph);
    if !keeps_wrappers && nodes.iter().any(|node| has_no_spelling(w, *node)) {
        return with_lost_content(w, &nodes);
    }
    nodes
}

/// C2-W-088, C2-W-124: `nodes` without the soft breaks at the end of the leaf block `e`, which write nothing. A line of a
/// line block and a cell have rules of their own for them.
fn lose_end_breaks<'n, 't>(c: &mut Check<'t>, e: N<'t>, nodes: &'n [N<'t>]) -> &'n [N<'t>] {
    let is_leaf = matches!(
        kind(e),
        NodeKind::Paragraph | NodeKind::Heading | NodeKind::DefinitionTerm
    );
    if !is_leaf || c.procedure != RepairProcedure::StageB {
        return nodes;
    }
    let is_break = |node: &N<'t>| kind(*node) == NodeKind::SoftBreak;
    let content = (nodes.iter()).rposition(|node| !is_break(node) && !is_blank_text(*node));
    let behind = content.map_or(0, |at| at + 1);
    let Some(end) = (nodes.iter().skip(behind).position(is_break)).map(|at| behind + at) else {
        return nodes;
    };
    let (kept, lost) = nodes.split_at(end);
    // C2-W-151: only the blanks are no loss. An empty text is a node that does not read back.
    let lost = (lost.iter()).filter(|node| is_break(node) || text(**node).is_empty());
    c.unread.extend(lost.map(|node| (*node, None)));
    kept
}

/// C2-W-016: a line of one CR at the start of the paragraph `e` is written as a blank line, so the CR is the one loss of
/// that line. Returns the number of children those lines span.
fn lose_blank_cr_lines<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    e: N<'t>,
    nodes: &[N<'t>],
) -> usize {
    if kind(e) != NodeKind::Paragraph || has(e, "attrs") || has(e, "lang") {
        return 0;
    }
    let mut lines = 0;
    for line in nodes.chunks_exact(2) {
        let [cr, end] = line else { break };
        if kind(*cr) != NodeKind::Text
            || kind(*end) != NodeKind::SoftBreak
            || text(*cr).trim_matches([' ', '\t']) != "\r"
        {
            break;
        }
        w.sources.line_ends.insert(id(*cr));
        c.inline_context.lost_blanks = true;
        lines += 1;
    }
    2 * lines
}

/// C2-A-069 and C2-W-124: an inline span cannot cross a stanza line.
/// Keep independent losses and replace only a missing wrapper around such spans.
fn locate_stanza_losses(c: &mut Check<'_>, owner: N<'_>, start: usize) {
    if kind(owner) != NodeKind::Line {
        return;
    }
    let mut additional = Vec::new();
    for (node, field) in c.losses.iter_mut().skip(start) {
        if field.is_some() {
            continue;
        }
        let mut spans = Vec::new();
        interrupted_spans(*node, &mut spans);
        if let Some((&first, rest)) = spans.split_first() {
            *node = first;
            additional.extend(rest.iter().map(|&n| (n, None)));
        }
    }
    c.losses.extend(additional);
}

// Only inline children are part of the line, not metadata or image descriptions.
fn interrupted_spans<'t>(parent: N<'t>, spans: &mut Vec<N<'t>>) {
    for child in written_inlines(parent) {
        if matches!(
            kind(child),
            NodeKind::Math | NodeKind::Code | NodeKind::RawInline | NodeKind::LiteralInline
        ) && holds_line_feed(child)
        {
            spans.push(child);
        } else if kind(child) == NodeKind::Ruby || !children(child).is_empty() {
            interrupted_spans(child, spans);
        }
    }
}

/// Whether `span` is written over more than one line. A code span is written without its blank lines (C2-W-016).
fn holds_line_feed(span: N<'_>) -> bool {
    if kind(span) == NodeKind::Code {
        return join_blank_lines(text(span)).contains('\n');
    }
    text(span).contains('\n')
}

fn code_spans(n: V<'_>) -> usize {
    let mut nodes = Vec::new();
    descendants(n, &mut nodes);
    nodes.iter().filter(|&&n| kind(n) == NodeKind::Code).count()
}

/// C2-W-088: a block that directly holds inline content, the unit of a kind round.
pub(super) fn is_leaf_block(e: N<'_>) -> bool {
    matches!(
        kind(e),
        NodeKind::Paragraph
            | NodeKind::CellParagraph
            | NodeKind::Heading
            | NodeKind::DefinitionTerm
            | NodeKind::Line
            | NodeKind::CitationDefinition
    )
}
