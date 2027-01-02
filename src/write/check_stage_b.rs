//! Ordered, parse-free repairs for a missing Stage B inline node (C2-W-125).

use super::escape::escape_at_opt;
use super::{
    Check, ListKey, N, ParsedInlines, ParsedSpan, RoundKind, Writer, children, closing_mark,
    escape_after, escape_at, escape_attribute_key, escape_before, escape_before_extension,
    escape_closer_before_brace, escape_in_content, escape_key_caret, escape_lone_bracket,
    escape_owner_mark, escape_text_note, id, is_break, is_escaped, is_unrepairable, last_text,
    list_key, reads_on, s, scan_lone_brackets, sign_runs, text, text_at, texts_below,
    write_inlines, written_newlines, written_texts_below,
};
use crate::ast::NodeKind;
use crate::view::V;
use crate::write::grammar::{self, byte, ch};
use crate::write::node::{has, kind};
use std::collections::{HashMap, HashSet};

pub(super) fn repair<'t>(
    w: &mut Writer<'t>,
    check: &mut Check<'t>,
    nodes: &[N<'t>],
    index: usize,
) -> bool {
    let Some(node) = nodes.get(index).copied() else {
        return false;
    };
    if is_unrepairable(w, node) || !check.respelled.insert(id(node)) {
        return false;
    }
    let mut repair = Repair {
        w,
        check,
        nodes,
        index,
        node,
    };
    repair.brace_before_node()
        || repair.smart_quote_right_neighbor()
        || repair.sigil_before_reference()
        || repair.dash_before_hyphen()
        || repair.closer_or_bracket()
        || repair.text_lengthens_node()
        || repair.name_absorbs_closer()
        || repair.early_note_closer()
        || repair.attribute_key()
        || repair.brace_across_breaks()
}

/// C2-I-035: where the missing node stands in a parsed text: inside an unattached attribute block, whose brace took it.
#[derive(Default)]
pub(in crate::write) struct AttributeText {
    holds: bool,
    /// The parsed text under the cursor, by its address, and how far it was searched for braces.
    text: usize,
    searched: usize,
    /// The last brace found and the end of the block it opens; the two are equal where it opens none.
    block: (usize, usize),
    /// Whether row one has the backslash for the brace of that block, which frees every node in it.
    repaired: bool,
}

impl AttributeText {
    /// Looks at the offset `at` of the parsed node `read`. Each text is walked once, as the cursor moves forward.
    pub(super) fn look(&mut self, read: Option<V<'_>>, at: usize) {
        self.holds = false;
        let Some(read) = read.filter(|read| kind(*read) == NodeKind::Text) else {
            return;
        };
        if self.text != id(read) || at < self.searched {
            *self = Self {
                text: id(read),
                ..Self::default()
            };
        }
        let value = text(read);
        if at >= self.block.1
            && let Some(found) = value
                .get(self.searched..at)
                .and_then(|passed| passed.rfind(ch::LBRACE))
        {
            let brace = self.searched + found;
            let end = crate::attr::parse_block(value, brace).map_or(brace, |(_, end)| end);
            self.block = (brace, end);
            self.repaired = false;
        }
        self.searched = at;
        self.holds = self.block.0 < at && at < self.block.1;
    }
}

/// The brace of the text `nodes[at]`, and whether another node stands behind that text.
#[derive(Clone, Copy)]
pub(in crate::write) struct LineBrace {
    at: usize,
    brace: usize,
    crossed: bool,
}

/// The inline list and index the last search for a brace on the line stopped at, and what it found.
pub(in crate::write) type LineSearch = (ListKey, usize, Option<LineBrace>);

struct Repair<'a, 't> {
    w: &'a mut Writer<'t>,
    check: &'a mut Check<'t>,
    nodes: &'a [N<'t>],
    index: usize,
    node: N<'t>,
}

impl<'t> Repair<'_, 't> {
    fn brace_before_node(&mut self) -> bool {
        // A glued literal brace can consume the next opener as a braced pair.
        let before = self
            .index
            .checked_sub(1)
            .and_then(|at| self.nodes.get(at))
            .and_then(|node| last_text(Some(*node)));
        if !self.next_text_prevents_node()
            && (self.brace_in_text_run()
                || (matches!(kind(self.node), NodeKind::Tag | NodeKind::Mention)
                    && self.brace_across_breaks())
                || self.brace_ending(before))
        {
            return true;
        }
        self.brace_before_own_attribute()
            || self.brace_at_content_tail()
            || self.nested_opening_brace()
            || self.last_content_brace()
            || (self.check.inline_context.parsed.text_only() && self.opening_brace(self.node))
            || (closing_mark(kind(self.node)).is_some_and(|mark| {
                children(self.node).first().is_some_and(|first| {
                    kind(first) == NodeKind::Text && text(first).as_bytes().first() == Some(&mark)
                })
            }) && self.opening_brace(self.node))
    }

    /// The text behind the node keeps it from forming, not a brace before it.
    fn next_text_prevents_node(&mut self) -> bool {
        text_at(self.nodes, self.index + 1)
            .is_some_and(|next| !text(next).starts_with(ch::RBRACE) && reads_on(self.node, next))
            || (self.check.round != RoundKind::Repeated
                && sign_runs::joined_run_end(self.w, self.check, self.nodes, self.index).is_some())
    }

    /// The last brace of the text run before the node, where the parse holds only text. A parse with line breaks
    /// uses the line-local row-one repair below before trying a later repair row.
    fn brace_in_text_run(&mut self) -> bool {
        if self.in_attribute_block() {
            let is_repaired = self.check.attribute_text.repaired || self.last_brace_on_line();
            self.check.attribute_text.repaired = is_repaired;
            return is_repaired;
        }
        let parsed = self.parsed_on_lines();
        if parsed.text_only() {
            return self.last_brace_on_line();
        }
        let glued = self
            .index
            .checked_sub(1)
            .and_then(|at| text_at(self.nodes, at))
            .is_some_and(|before| text(before).ends_with(ch::LBRACE));
        if glued && self.note_beside_text_note() {
            return self.last_brace_on_line();
        }
        let across = kind(self.node) != NodeKind::Text && parsed.text_or_breaks();
        // Past another node, a brace this round already escaped reads on into this one too: one overlapping
        // stretch, which needs no row of its own across line breaks either (carve-js#6468).
        across
            && (if glued {
                self.last_brace_on_line()
            } else {
                self.escaped_brace_past_node()
            })
    }

    fn in_attribute_block(&self) -> bool {
        self.check.attribute_text.holds && self.check.round != RoundKind::Repeated
    }

    /// The node is a note whose neighbor text holds a `^[` too. A `{` right before the note takes its caret, so row one
    /// decides before a later row asks for the bracket of that text.
    fn note_beside_text_note(&self) -> bool {
        let before = self
            .index
            .checked_sub(1)
            .and_then(|at| text_at(self.nodes, at));
        kind(self.node) == NodeKind::InlineFootnote
            && (before.is_some_and(|before| text(before).contains(grammar::INLINE_NOTE))
                || text_at(self.nodes, self.index + 1)
                    .is_some_and(|next| text(next).starts_with(grammar::INLINE_NOTE)))
    }

    /// The nearest brace before the node on its line stands past another node and this round escaped it.
    fn escaped_brace_past_node(&self) -> bool {
        let before = self.nodes.get(..self.index).unwrap_or_default();
        let mut crossed = false;
        for &node in before.iter().rev() {
            if is_break(Some(node)) {
                break;
            }
            if kind(node) != NodeKind::Text {
                crossed = true;
            } else if let Some(brace) = text(node).rfind(ch::LBRACE) {
                return crossed && is_escaped(self.w, self.check, node, brace);
            }
        }
        false
    }

    /// Row one: the nearest brace before the node on its line. Past another node, only a brace this round already
    /// escaped reads on into both, one overlapping stretch (carve-js#6468).
    fn last_brace_on_line(&mut self) -> bool {
        let Some(LineBrace { at, brace, crossed }) = self.find_line_brace() else {
            return false;
        };
        let Some(&node) = self.nodes.get(at) else {
            return false;
        };
        if crossed {
            return is_escaped(self.w, self.check, node, brace);
        }
        let placed = escape_at(self.w, self.check, node, brace);
        // This row asks for the brace, whatever trial of another node placed it first.
        self.check.rowless_trials.remove(&(id(node), brace));
        self.check.bare_rows.insert((id(node), brace));
        let starts_line = at
            .checked_sub(1)
            .is_none_or(|k| is_break(self.nodes.get(k).copied()));
        // C2-W-088: the backslash of a line-start brace that reads on into the line's inline node gives no kind.
        if placed && brace == 0 && starts_line {
            self.check.text_braces.insert((id(node), 0));
        }
        placed
    }

    /// The last brace of the texts before the node on its line. A later node of the list searches only the nodes
    /// behind the earlier one, so many nodes on one line stay linear.
    fn find_line_brace(&mut self) -> Option<LineBrace> {
        let list = list_key(self.nodes);
        let (start, known) = self
            .check
            .line_brace
            .filter(|(key, upto, _)| *key == list && *upto <= self.index)
            .map_or((0, None), |(_, upto, known)| (upto, known));
        let between = self.nodes.get(start..self.index).unwrap_or_default();
        let mut crossed = false;
        let mut found = None;
        let mut ended = false;
        for (k, &node) in between.iter().enumerate().rev() {
            if is_break(Some(node)) {
                ended = true;
                break;
            }
            if kind(node) != NodeKind::Text {
                crossed = true;
            } else if let Some(brace) = text(node).rfind(ch::LBRACE) {
                let at = start + k;
                found = Some(LineBrace { at, brace, crossed });
                break;
            }
        }
        if found.is_none() && !ended {
            found = known.map(|known: LineBrace| LineBrace {
                crossed: known.crossed || crossed,
                ..known
            });
        }
        self.check.line_brace = Some((list, self.index, found));
        found
    }

    /// Row one across the lines of the leaf block, before any later repair row places a backslash.
    fn brace_across_breaks(&mut self) -> bool {
        let reads_past = text_at(self.nodes, self.index + 1)
            .is_some_and(|next| !text(next).starts_with(ch::RBRACE) && reads_on(self.node, next));
        if reads_past
            || kind(self.node) == NodeKind::Text
            || !self.parsed_on_lines().text_or_breaks()
        {
            return false;
        }
        self.last_brace_on_line()
    }

    /// The line each node of the list starts on, counted once per list: counting again for every repair would
    /// write the nodes before it each time.
    fn line_starts(&mut self) -> &[usize] {
        let key = list_key(self.nodes);
        if self
            .check
            .node_lines
            .as_ref()
            .is_none_or(|(k, _)| *k != key)
        {
            let flags = self.check.flags;
            let mut starts = Vec::with_capacity(self.nodes.len() + 1);
            let mut line = 0;
            starts.push(line);
            for &node in self.nodes {
                line += written_newlines(self.w, flags, node);
                starts.push(line);
            }
            self.check.node_lines = Some((key, starts));
        }
        self.check
            .node_lines
            .as_ref()
            .map_or(&[], |(_, starts)| starts.as_slice())
    }

    /// The parse of the lines the node spans: the brace row one looks for stands on its first line, so a construct
    /// on another line of the leaf takes no part. A repeated round keeps the parse of the whole list.
    fn parsed_on_lines(&mut self) -> ParsedInlines {
        let whole = self.check.inline_context.parsed;
        if self.check.round == RoundKind::Repeated || whole != ParsedInlines::Other {
            return whole;
        }
        let Some(spans) = self.check.parsed_lines.take() else {
            return whole;
        };
        let index = self.index;
        let starts = self.line_starts();
        let start = starts.get(index).copied().unwrap_or(0);
        let end = starts.get(index + 1).copied().unwrap_or(start);
        let held = i64::try_from(start)
            .ok()
            .zip(i64::try_from(end).ok())
            .map_or(whole, |(s, e)| ParsedSpan::on_lines(&spans, s, e));
        self.check.parsed_lines = Some(spans);
        held
    }

    /// A brace that ends the last text before the node, glued to another brace where the parse holds more than text.
    fn brace_ending(&mut self, before: Option<N<'t>>) -> bool {
        let Some(before) = before else {
            return false;
        };
        let value = text(before);
        value.ends_with(ch::LBRACE)
            && (self.parsed_on_lines().text_only() || value.ends_with(grammar::INCLUDE_OPEN))
            && escape_at(self.w, self.check, before, value.len() - 1)
    }

    fn brace_before_own_attribute(&mut self) -> bool {
        let Some(first) = children(self.node)
            .first()
            .filter(|first| kind(*first) == NodeKind::Text)
        else {
            return false;
        };
        let value = text(first).as_bytes();
        let equals = value.iter().position(|byte| !crate::attr::name_char(*byte));
        let Some(equals) = equals else { return false };
        if value.get(equals..equals + 2) != Some(&[byte::ASSIGN, byte::LBRACE]) {
            return false;
        }
        let written = write_inlines(
            self.w,
            self.nodes.get(self.index..).unwrap_or_default(),
            self.check.flags,
        );
        written.starts_with(ch::LBRACE)
            && crate::attr::parse_block(&written, 0).is_some()
            && escape_at(self.w, self.check, first, equals + 1)
    }

    fn brace_at_content_tail(&mut self) -> bool {
        let Some(next) = text_at(self.nodes, self.index + 1) else {
            return false;
        };
        let Some(last) = last_text(Some(self.node)) else {
            return false;
        };
        if closing_mark(kind(self.node)).is_none() || !text(next).starts_with(ch::RBRACE) {
            return false;
        }
        let value = text(last);
        value.rfind(ch::LBRACE).is_some_and(|brace| {
            value
                .get(brace + 1..)
                .is_some_and(|tail| tail.as_bytes().contains(&byte::ASSIGN))
                && escape_at(self.w, self.check, last, brace)
        })
    }

    fn nested_opening_brace(&mut self) -> bool {
        let mut last_texts = LastTexts::default();
        let mut pending = vec![self.node];
        while let Some(node) = pending.pop() {
            if closing_mark(kind(node)).is_some()
                && self.opening_brace_in(node, last_texts.of(node))
            {
                return true;
            }
            pending.extend(children(node).iter());
        }
        false
    }

    /// Row one: the last brace inside a missing pair's content that opens something reads on past its closer.
    fn last_content_brace(&mut self) -> bool {
        if closing_mark(kind(self.node)).is_none() {
            return false;
        }
        let repeated = self.check.round == RoundKind::Repeated;
        for node in texts_below(self.node).into_iter().rev() {
            let value = text(node);
            for (at, _) in value.match_indices(ch::LBRACE).rev() {
                if (repeated || brace_opens(value, at)) && escape_at(self.w, self.check, node, at) {
                    if !repeated {
                        self.check.bare_rows.insert((id(node), at));
                    }
                    return true;
                }
            }
        }
        false
    }

    /// The last unescaped brace of the node's last text that a braced mark follows, or its closing mark at the end.
    fn opening_brace(&mut self, node: N<'t>) -> bool {
        self.opening_brace_in(node, last_text(Some(node)))
    }

    fn opening_brace_in(&mut self, node: N<'t>, last: Option<N<'t>>) -> bool {
        let Some(last) = last else {
            return false;
        };
        let found = (0..text(last).len())
            .rev()
            .filter(|&at| opens_braced(node, last, at))
            .find(|&at| !is_escaped(self.w, self.check, last, at));
        escape_at_opt(self.w, self.check, last, found)
    }

    fn smart_quote_right_neighbor(&mut self) -> bool {
        kind(self.node) == NodeKind::SmartPunctuation
            && matches!(
                s(self.node, "kind"),
                Some("right_single_quote" | "right_double_quote")
            )
            && escape_after(self.w, self.check, self.nodes, self.index)
    }

    fn sigil_before_reference(&mut self) -> bool {
        kind(self.node) == NodeKind::FootnoteRef
            && escape_before(self.w, self.check, self.nodes, self.index)
    }

    fn dash_before_hyphen(&mut self) -> bool {
        grammar::is_dash(self.node)
            && text_at(self.nodes, self.index + 1)
                .is_some_and(|next| text(next).starts_with(ch::HYPHEN))
            && escape_after(self.w, self.check, self.nodes, self.index)
    }

    fn closer_or_bracket(&mut self) -> bool {
        escape_before_extension(self.w, self.check, self.nodes, self.index)
            || escape_closer_before_brace(self.w, self.check, self.nodes, self.index)
            || self.unclosed_brackets()
            || self.bare_row(|w, c, node| escape_owner_mark(w, c, node))
            || escape_in_content(self.w, self.check, self.node)
            || escape_lone_bracket(self.w, self.check, self.node)
            || escape_key_caret(self.w, self.check, self.node)
    }

    /// Records the escape a C2-W-125 row places in the bare round (carve#7900).
    fn bare_row(&mut self, place: impl FnOnce(&Writer<'t>, &mut Check<'t>, N<'t>) -> bool) -> bool {
        if !place(self.w, self.check, self.node) {
            return false;
        }
        if self.check.round == RoundKind::Ordinary
            && let Some(&(node, at)) = self.check.escapes.last()
        {
            self.check.bare_rows.insert((id(node), at));
        }
        true
    }

    fn unclosed_brackets(&mut self) -> bool {
        if !grammar::bracket_barrier(kind(self.node)) {
            return false;
        }
        let mut asked = false;
        for (node, at, _) in scan_lone_brackets(self.w, self.check, self.node) {
            if text(node).as_bytes().get(at) == Some(&byte::LBRACKET)
                && escape_at(self.w, self.check, node, at)
            {
                self.check.closers.insert((id(node), at));
                asked = true;
            }
        }
        self.check.cut |= asked;
        asked
    }

    /// Only the sign and its text decide this repair, so it neither discards the trials of a round nor goes with them.
    fn escape_behind_sign(&mut self, sign: usize) -> bool {
        if !escape_after(self.w, self.check, self.nodes, sign) {
            return false;
        }
        if let Some(next) = text_at(self.nodes, sign + 1) {
            self.check.sign_escapes.insert((id(next), 0));
        }
        true
    }

    fn text_lengthens_node(&mut self) -> bool {
        if let Some(end) = sign_runs::joined_run_end(self.w, self.check, self.nodes, self.index) {
            return self.escape_behind_sign(end);
        }
        // The comparison goes on behind this sign, so the text that merges with the next one is escaped here.
        if sign_runs::restored_before_merge(self.w, self.check, self.nodes, self.index) {
            return self.escape_behind_sign(self.index);
        }
        matches!(
            kind(self.node),
            NodeKind::Code
                | NodeKind::LiteralInline
                | NodeKind::Math
                | NodeKind::RawInline
                | NodeKind::Mention
                | NodeKind::Tag
                | NodeKind::Link
                | NodeKind::Image
                | NodeKind::Autolink
                | NodeKind::InlineFootnote
        ) && escape_after(self.w, self.check, self.nodes, self.index)
    }

    /// C2-W-125 case six also applies when the name swallowed its parent's closer.
    fn name_absorbs_closer(&mut self) -> bool {
        let Some(mark) = closing_mark(kind(self.node)) else {
            return false;
        };
        let content = children(self.node);
        let Some(start) = content.len().checked_sub(2) else {
            return false;
        };
        let (Some(name), Some(tail)) = (content.get(start), content.get(start + 1)) else {
            return false;
        };
        let field = match kind(name) {
            NodeKind::Tag => "name",
            NodeKind::Mention => "target",
            _ => return false,
        };
        if has(name, "attrs") || kind(tail) != NodeKind::Text {
            return false;
        }
        let suffix = text(tail);
        // C2-W-099 already breaks a text run at the second hyphen.
        if suffix.is_empty()
            || suffix.contains(grammar::HYPHEN_RUN)
            || !suffix.bytes().all(|b| grammar::SIGIL_NOT_LAST.has(b))
        {
            return false;
        }
        let Some(value) = s(name, field) else {
            return false;
        };
        let bare = format!("{value}{suffix}{}", char::from(mark));
        crate::inline::sigil_name(&bare, 0) == Some(bare.len())
            && escape_at(self.w, self.check, tail, suffix.len() - 1)
    }

    fn early_note_closer(&mut self) -> bool {
        escape_text_note(
            self.w,
            self.check,
            self.nodes.get(..self.index).unwrap_or_default(),
        )
    }

    fn attribute_key(&mut self) -> bool {
        escape_attribute_key(
            self.w,
            self.check,
            self.nodes.get(self.index..).unwrap_or_default(),
        )
    }
}

/// A backtick run of the text of a missing node's siblings, in written order.
struct TickRun<'t> {
    /// Its backticks.
    len: usize,
    /// The backticks the parse reads as the run: an escaped first one is not part of it.
    bare: usize,
    /// It ends a text glued before a code span, which takes a backslash on each backtick (C2-W-125, case six).
    glued: bool,
    /// The sibling it is written in.
    sibling: usize,
    /// The text node it is written in.
    text: N<'t>,
}

/// Whether a bare backtick run in the content of the bracketed `es[i]` pairs with a run of the same length behind
/// it, so the parse holds a code span that no C2-W-088 candidate escapes: the bulk candidate escapes only the first
/// backtick of each run, and a longer run keeps a bare backtick that a later run closes. Where that code span
/// stands in or across `es[i]`, `es[i]` is lost; where it stands wholly in other siblings, the text that holds the
/// longer run does not read back (C2-W-124). Reports that node where it holds.
pub(super) fn lose_code_across_closer<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    es: &[N<'t>],
    i: usize,
) -> bool {
    let Some(&e) = es
        .get(i)
        .filter(|&&e| closing_mark(kind(e)) == Some(byte::RBRACKET))
    else {
        return false;
    };
    let Some(lost) = code_across_closer(w, c, es, i) else {
        return false;
    };
    c.losses.push((lost.unwrap_or(e), None));
    true
}

/// `Some(None)` where the kept code span stands in or across `es[i]`, else `Some(Some(text))` with the text of its opener.
fn code_across_closer<'t>(
    w: &Writer<'t>,
    c: &Check<'t>,
    es: &[N<'t>],
    i: usize,
) -> Option<Option<N<'t>>> {
    let has_tick = |&t: &N<'t>| text(t).contains(ch::TICK);
    if !es
        .get(i)
        .is_some_and(|&e| written_texts_below(e).iter().any(has_tick))
    {
        return None;
    }
    let runs = tick_runs(w, c, es);
    let inside: HashSet<usize> = runs
        .iter()
        .filter(|r| r.sibling == i)
        .map(|r| r.bare)
        .collect();
    if !runs
        .iter()
        .any(|r| r.sibling > i && inside.contains(&r.bare))
    {
        return None;
    }
    runs.iter().enumerate().find_map(|(at, run)| {
        if run.len < 2 || run.glued {
            return None;
        }
        let close = runs
            .get(at + 1..)
            .unwrap_or_default()
            .iter()
            .find(|r| r.len == run.len - 1)?;
        Some((run.sibling > i || close.sibling < i).then_some(run.text))
    })
}

fn tick_runs<'t>(w: &Writer<'t>, c: &Check<'t>, es: &[N<'t>]) -> Vec<TickRun<'t>> {
    let mut runs = Vec::new();
    for (sibling, &node) in es.iter().enumerate() {
        let texts = if kind(node) == NodeKind::Text {
            vec![node]
        } else {
            written_texts_below(node)
        };
        let before_code = es
            .get(sibling + 1)
            .is_some_and(|&n| grammar::starts_code_run(kind(n)));
        for t in texts {
            let b = text(t).as_bytes();
            let mut at = 0;
            while at < b.len() {
                if b.get(at) != Some(&byte::TICK) {
                    at += 1;
                    continue;
                }
                let start = at;
                while b.get(at) == Some(&byte::TICK) {
                    at += 1;
                }
                runs.push(TickRun {
                    len: at - start,
                    bare: at - start - usize::from(is_escaped(w, c, t, start)),
                    glued: before_code && kind(node) == NodeKind::Text && at == b.len(),
                    sibling,
                    text: t,
                });
            }
        }
    }
    runs
}

/// Whether the parse of the bracketed `e` opens a bracket construct where the text of `e` starts with `[`.
pub(super) fn opens_first_bracket(e: N<'_>, a: V<'_>) -> bool {
    let starts = children(e).first().is_some_and(|first| {
        kind(first) == NodeKind::Text && text(first).starts_with(ch::LBRACKET)
    });
    starts
        && children(a)
            .first()
            .is_some_and(|first| grammar::bracket_construct(kind(first)))
}

/// A brace that starts a braced opener or an attribute block, so it can read on past the closer behind it.
fn brace_opens(value: &str, at: usize) -> bool {
    let rest = value.get(at + 1..).unwrap_or_default().as_bytes();
    let Some(&next) = rest.first() else {
        return false;
    };
    if grammar::is_braced_mark(next) {
        return true;
    }
    if matches!(next, byte::CLASS | byte::ID) {
        return value[at + 2..]
            .chars()
            .next()
            .is_some_and(grammar::class_or_id_next);
    }
    if !grammar::KEY_START.has(next) {
        return false;
    }
    let key = rest
        .iter()
        .position(|&b| !grammar::PROBE_KEY.has(b))
        .unwrap_or(rest.len());
    rest.get(key) == Some(&byte::ASSIGN)
}

/// The last text below each node of one walk, found once per chain of last children (carve-rs#5718: a lookup per
/// node walked each chain again, quadratic in the nesting depth).
#[derive(Default)]
struct LastTexts<'t> {
    known: HashMap<usize, Option<N<'t>>>,
}

impl<'t> LastTexts<'t> {
    fn of(&mut self, node: N<'t>) -> Option<N<'t>> {
        let mut chain = Vec::new();
        let mut at = Some(node);
        let found = loop {
            let Some(n) = at else { break None };
            if let Some(known) = self.known.get(&id(n)) {
                break *known;
            }
            chain.push(id(n));
            if kind(n) == NodeKind::Text {
                break Some(n);
            }
            at = children(n).last();
        };
        for key in chain {
            self.known.insert(key, found);
        }
        found
    }
}

/// Whether the byte at `at` of the last text of `owner` is a brace that a braced mark follows, or the closing mark of
/// `owner` at the end of the text.
fn opens_braced(owner: N<'_>, last: N<'_>, at: usize) -> bool {
    let value = text(last).as_bytes();
    value.get(at) == Some(&byte::LBRACE)
        && value
            .get(at + 1)
            .copied()
            .or(closing_mark(kind(owner)))
            .is_some_and(grammar::is_braced_mark)
}
