//! Reconcile overlapping repairs against the bare inline sequence.
use super::super::node::{N, children, id, s, text};
use super::super::state::Writer;
use super::{Check, escape_at};
use crate::ast::NodeKind;
use crate::view::Arr;
use crate::write::grammar::{self, byte, ch};
use crate::write::node::kind;

pub(super) fn repair<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    written: &[N<'t>],
    parsed: Arr<'_>,
    start: usize,
    constructs: usize,
) {
    if parsed.iter().any(|n| {
        kind(n) == NodeKind::FootnoteRef || kind(n) == NodeKind::Link && grammar::content_label(n)
    }) {
        repair_notes(w, c, written, parsed);
    }
    let empty_link = parsed
        .iter()
        .any(|n| kind(n) == NodeKind::Link && children(n).is_empty());
    let carets = repair_siblings(w, c, written, empty_link);
    if !carets.is_empty() {
        for (node, at) in c.escapes.split_off(start.min(c.escapes.len())) {
            if carets.contains(&(id(node), at)) {
                c.removed_escape(id(node));
            } else {
                c.escapes.push((node, at));
            }
        }
        let tail = c.constructs.split_off(constructs.min(c.constructs.len()));
        c.constructs.extend(
            tail.into_iter()
                .filter(|(n, at)| !carets.contains(&(id(*n), *at))),
        );
    }
    let brace = c.escapes.iter().skip(start).any(|(n, at)| {
        matches!(
            text(*n).as_bytes().get(*at),
            Some(&byte::LBRACE | &byte::RBRACE)
        )
    });
    if brace || !c.constructs.is_empty() {
        repair_attributes(w, c, written, start);
    }
}

fn repair_siblings<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    written: &[N<'t>],
    empty_link: bool,
) -> std::collections::HashSet<(usize, usize)> {
    let mut carets = std::collections::HashSet::new();
    for pair in written.windows(2) {
        if let [pair, tail] = pair
            && kind(*tail) == NodeKind::Text
            && text(*tail).starts_with(ch::RBRACE)
        {
            repair_pair(w, c, *pair, *tail);
        }
        if let [before, link] = pair
            && kind(*before) == NodeKind::Text
            && kind(*link) == NodeKind::Link
        {
            if let Some(key) = link_caret(*before, *link) {
                carets.insert(key);
            }
            if empty_link {
                displaced_link(w, c, *before, *link);
            }
        }
    }
    carets
}

/// A bracket outside the early note is an extra construct only if the
/// intended siblings do not already account for it.
fn repair_notes<'t>(w: &Writer<'t>, c: &mut Check<'t>, written: &[N<'t>], parsed: Arr<'_>) {
    let extra = |n: N<'_>| matches!(kind(n), NodeKind::Link | NodeKind::FootnoteRef);
    if parsed.iter().filter(|n| extra(*n)).count() <= written.iter().filter(|n| extra(**n)).count()
    {
        return;
    }
    for &note in written
        .iter()
        .filter(|n| kind(**n) == NodeKind::InlineFootnote)
    {
        for node in children(note).iter().filter(|n| kind(*n) == NodeKind::Text) {
            if let Some(at) = text(node).find(ch::LBRACKET) {
                report_bracket(w, c, node, at);
                break;
            }
        }
    }
}

fn displaced_link<'t>(w: &Writer<'t>, c: &mut Check<'t>, before: N<'t>, link: N<'t>) {
    if let Some(first) = children(link).first()
        && kind(first) == NodeKind::Text
        && text(first) == "["
    {
        report_bracket(w, c, first, 0);
        if text(before).ends_with(grammar::INLINE_NOTE) {
            escape_at(w, c, before, text(before).len() - 1);
        }
    }
}

/// C2-I-035 makes an unattached attribute one atom. The missing
/// inlines inside it share the row-one repair on its opening brace.
fn repair_attributes<'t>(w: &Writer<'t>, c: &mut Check<'t>, written: &[N<'t>], start: usize) {
    let repairs = literal_attributes(written);
    if repairs.is_empty() || start > c.escapes.len() {
        return;
    }
    // One pass over this comparison's escapes. Earlier comparisons may have
    // many pending repairs unrelated to these siblings.
    let mut closers: std::collections::HashSet<_> = repairs.iter().map(|r| r.closer).collect();
    let mut dropped = std::collections::HashSet::new();
    for (node, at) in c.escapes.split_off(start) {
        let key = (id(node), at);
        if closers.remove(&key) {
            c.removed_escape(key.0);
            dropped.insert(key);
        } else {
            c.escapes.push((node, at));
        }
    }
    for Attribute {
        first,
        offset,
        closer,
    } in repairs
    {
        let trial = c.rowless_trials.remove(&(id(first), offset));
        if dropped.remove(&closer) || trial || !c.constructs.is_empty() {
            escape_at(w, c, first, offset);
        }
    }
}

struct Attribute<'t> {
    first: N<'t>,
    offset: usize,
    closer: (usize, usize),
}

fn literal_attributes<'t>(written: &[N<'t>]) -> Vec<Attribute<'t>> {
    let mut repairs = Vec::new();
    let mut open = None;
    let mut spelling = String::new();
    let mut swallowed = false;
    let mut tag_end = None;
    for &node in written {
        if kind(node) == NodeKind::Text {
            for (at, mark) in text(node).char_indices() {
                if mark == ch::LBRACE {
                    open = Some((node, at));
                    spelling.clear();
                    swallowed = false;
                    tag_end = None;
                }
                if open.is_some() {
                    spelling.push(mark);
                }
                if mark == ch::RBRACE
                    && let Some((first, offset)) = open.take()
                    && swallowed
                    && complete_attribute(&spelling, tag_end)
                {
                    repairs.push(Attribute {
                        first,
                        offset,
                        closer: (id(node), at),
                    });
                }
            }
        } else if open.is_some() && atom_part(node, &mut spelling) {
            if kind(node) == NodeKind::Tag {
                tag_end.get_or_insert(spelling.len());
            }
            swallowed = true;
        } else {
            open = None;
        }
    }
    repairs
}

/// A tag with trailing text takes its own name-tail repair. Only a
/// complete tag can be swallowed by the literal attribute.
fn complete_attribute(spelling: &str, tag_end: Option<usize>) -> bool {
    tag_end.is_none_or(|end| spelling.len() == end + 1)
        && crate::attr::parse_block(spelling, 0).is_some()
}

fn atom_part(node: N<'_>, spelling: &mut String) -> bool {
    match kind(node) {
        NodeKind::Tag => {
            spelling.push('#');
            spelling.push_str(s(node, "name").unwrap_or(""));
        }
        NodeKind::SmartPunctuation => spelling.push_str(crate::write::smart::source(node)),
        _ => return false,
    }
    true
}

/// A caret before a link is outside its label. An unfinished note
/// cannot claim it as a new opener inside the same bracket context.
fn link_caret(before: N<'_>, link: N<'_>) -> Option<(usize, usize)> {
    let prefix = text(before).strip_suffix(ch::CARET)?;
    let first = children(link).first()?;
    (prefix.ends_with(grammar::INLINE_NOTE)
        && kind(first) == NodeKind::Text
        && text(first).contains(ch::LBRACKET))
    .then(|| (id(before), prefix.len()))
}

/// Report the actual text opener of a link displaced into the label.
fn report_bracket<'t>(w: &Writer<'t>, c: &mut Check<'t>, first: N<'t>, at: usize) {
    escape_at(w, c, first, at);
    c.closers.remove(&(id(first), at));
    c.constructs.push((first, at));
    c.lone_kinds.insert((id(first), at));
}

/// A braced opener inside a bare pair can consume the pair's closer
/// and a following brace. Neither byte is a closer of a braced node
/// in the tree. C2-W-088 tries the pair form before authored fallback.
fn repair_pair<'t>(w: &Writer<'t>, c: &mut Check<'t>, pair: N<'t>, tail: N<'t>) {
    let mark = match kind(pair) {
        NodeKind::Emphasis => ch::EMPHASIS,
        NodeKind::Strong => ch::STRONG,
        _ => return,
    };
    let Some(last) = children(pair).last().filter(|n| kind(*n) == NodeKind::Text) else {
        return;
    };
    let Some(prefix) = text(last)
        .strip_suffix(mark)
        .filter(|s| s.ends_with(ch::LBRACE))
    else {
        return;
    };
    if w.form(pair) != 0 || w.braced_anyway.contains(&id(pair)) {
        return;
    }
    let inside = c.drop_escape(id(last), prefix.len());
    let outside = c.drop_escape(id(tail), 0);
    if (inside || outside) && !c.forms.iter().any(|n| id(*n) == id(pair)) {
        super::change_form(c, pair);
    }
}
