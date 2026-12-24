//! Text openers that crowd the inline cap (C2-I-118) without an effect of their own (carve#8716).

use super::super::node::{N, text};
use super::super::state::Writer;
use super::brackets;
use crate::ast::NodeKind;
use crate::view::Arr;
use crate::write::grammar::byte;
use crate::write::node::kind;

/// The bare opening brackets of a `group` past the cap whose closing bracket in the same text carries the backslash.
/// Such an opener stays open to the end of the content, and a backslash of its own frees its place.
pub(super) fn openers<'t>(w: &Writer<'t>, group: Arr<'t>) -> Vec<(N<'t>, usize)> {
    let mut out = Vec::new();
    if !brackets::reaches_cap(group) {
        return out;
    }
    let mut pending: Vec<_> = group.iter().collect();
    while let Some(node) = pending.pop() {
        if kind(node) == NodeKind::Text {
            half_escaped(w, node, &mut out);
            continue;
        }
        super::super::node::for_each_slot(node, false, &mut |slot, _, _| {
            pending.extend(slot.iter());
        });
    }
    out
}

fn half_escaped<'t>(w: &Writer<'t>, node: N<'t>, out: &mut Vec<(N<'t>, usize)>) {
    let held = w.escapes_of(node);
    let mut open = Vec::new();
    for (at, byte) in text(node).bytes().enumerate() {
        match byte {
            byte::LBRACKET => open.push(at),
            byte::RBRACKET => {
                let opener = open.pop();
                if held.binary_search(&at).is_ok() {
                    let bare = opener.filter(|at| held.binary_search(at).is_err());
                    out.extend(bare.map(|at| (node, at)));
                }
            }
            _ => {}
        }
    }
}
