//! The opener shape of a written line start, and whether an escape was already asked there.

use super::super::node::id;
use super::unheld::run_text;
use super::{Check, opener_offsets, text_at};
use crate::ast::NodeKind;
use crate::view::V;
use crate::write::grammar::{self, byte, ch};
use crate::write::node::kind;

pub(super) fn has_opener_shape(nodes: &[V<'_>], from: usize) -> bool {
    let Some(n) = nodes.get(from) else {
        return false;
    };
    if kind(n) != NodeKind::Text {
        return true;
    }
    let v = run_text(nodes, from);
    let v = v.as_ref();
    match v.as_bytes().first() {
        None => false,
        // A pipe needs another pipe to close a row (C2-B-166); one pipe opens no block.
        Some(&byte::PIPE) => v.get(1..).is_some_and(|rest| rest.contains(ch::PIPE)),
        Some(b) => !grammar::ORDERED_PREFIX.has(*b) || opener_offsets(v).len() > 1,
    }
}

/// Whether an escape was already asked in the text run at `nodes[from]`.
pub(super) fn is_pending(c: &Check<'_>, nodes: &[V<'_>], from: usize) -> bool {
    let mut k = from;
    while let Some(n) = text_at(nodes, k) {
        if c.marks.contains_key(&id(n)) {
            return true;
        }
        k += 1;
    }
    false
}

/// C2-W-090, C2-W-099: the byte of `value` that takes the backslash of a block starting at `at`: the delimiter of an
/// ordered marker, the second hyphen of a hyphen run, else the first character.
pub(super) fn nested_opener(value: &str, at: usize) -> usize {
    let b = value.as_bytes();
    if b.get(at..)
        .is_some_and(|tail| tail.starts_with(grammar::HYPHEN_RUN.as_bytes()))
    {
        return at + grammar::HYPHEN_OFFSET;
    }
    at + b.get(at..).map_or(0, |rest| {
        rest.iter()
            .take_while(|&&c| grammar::ORDERED_PREFIX.has(c))
            .count()
    })
}
