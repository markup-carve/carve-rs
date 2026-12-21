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
) {
    if parsed.iter().any(|n| kind(n) == NodeKind::Link && grammar::content_label(n)) {
        for &note in written.iter().filter(|n| kind(**n) == NodeKind::InlineFootnote) {
            if let Some(first) = children(note).first()
                && kind(first) == NodeKind::Text && text(first).starts_with(ch::LBRACKET)
                && children(note).iter().any(|n| kind(n) == NodeKind::Link)
            {
                report_bracket(w, c, first);
            }
        }
    }
    for pair in written.windows(2) {
        if let [before, link] = pair && kind(*before) == NodeKind::Text && kind(*link) == NodeKind::Link {
            repair_link(c, *before, *link);
            if let Some(first) = children(*link).first()
                && kind(first) == NodeKind::Text && text(first).starts_with(ch::LBRACKET)
                && parsed.iter().any(|n| kind(n) == NodeKind::Link && children(n).is_empty())
            {
                report_bracket(w, c, first);
            }
        }
    }
    if c.escapes.iter().skip(start).any(|(n, at)| text(*n).as_bytes().get(*at) == Some(&byte::RBRACE)) {
        repair_attributes(w, c, written);
    }
}

/// C2-I-035 makes an unattached attribute one atom. The missing
/// inlines inside it share the row-one repair on its opening brace.
fn repair_attributes<'t>(w: &Writer<'t>, c: &mut Check<'t>, written: &[N<'t>]) {
    let mut open = None;
    let mut spelling = String::new();
    let mut swallowed = false;
    for &node in written {
        if kind(node) == NodeKind::Text {
            for (at, mark) in text(node).char_indices() {
                if mark == ch::LBRACE {
                    open = Some((node, at));
                    spelling.clear();
                    swallowed = false;
                }
                if open.is_some() {
                    spelling.push(mark);
                }
                if mark == ch::RBRACE && let Some((first, offset)) = open.take()
                    && swallowed && crate::attr::parse_block(&spelling, 0).is_some()
                    && c.drop_escape(id(node), at)
                {
                    escape_at(w, c, first, offset);
                }
            }
        } else if open.is_some() && atom_part(node, &mut spelling) {
            swallowed = true;
        } else {
            open = None;
        }
    }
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
fn repair_link(c: &mut Check<'_>, before: N<'_>, link: N<'_>) {
    if let Some(prefix) = text(before).strip_suffix(ch::CARET)
        && prefix.ends_with(grammar::INLINE_NOTE)
        && children(link).first().is_some_and(|n| kind(n) == NodeKind::Text && text(n).contains(ch::LBRACKET))
    {
        c.drop_escapes(id(before), prefix.len());
        c.constructs.retain(|(n, at)| id(*n) != id(before) || *at != prefix.len());
    }
}

/// Report the actual text opener of a link displaced into the label.
fn report_bracket<'t>(w: &Writer<'t>, c: &mut Check<'t>, first: N<'t>) {
    escape_at(w, c, first, 0);
    c.closers.remove(&(id(first), 0));
    c.constructs.push((first, 0));
    c.lone_kinds.insert((id(first), 0));
}
