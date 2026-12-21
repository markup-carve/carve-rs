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
