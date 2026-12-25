//! Child traversal rules used by the unheld opener map.

use crate::ast::NodeKind;
use crate::write::check::refs;
use crate::write::node::{N, children, is_break, kind, s};
use crate::write::note_pairs::holds_lost_wrapper;

/// The flags the content of `n` is written with, by which the write recorded its spellings: C2-W-069, C2-W-070 for a
/// paired emphasis or strong.
pub(super) fn content_spelling_flags(n: N<'_>, flags: u32) -> u32 {
    use crate::write::inline::{AT_PAIRED_END, IN_BRACKET, IN_EMPHASIS, IN_NOTE, IN_STRONG};
    match kind(n) {
        NodeKind::Emphasis => (flags & !AT_PAIRED_END) | IN_EMPHASIS | AT_PAIRED_END,
        NodeKind::Strong => (flags & !AT_PAIRED_END) | IN_STRONG | AT_PAIRED_END,
        NodeKind::Link => (flags & !AT_PAIRED_END) | IN_BRACKET,
        // C2-I-089: in a note a caret stays bare. The loss of a wrapper is no sign that the note did not form.
        NodeKind::InlineFootnote if holds_lost_wrapper(n) && !loses_closer(n) => {
            (flags & !AT_PAIRED_END) | IN_NOTE
        }
        _ => flags,
    }
}

/// C2-I-077: whether a line comment inside `n` takes the closer behind it, so that the note does not form.
fn loses_closer(n: N<'_>) -> bool {
    let kids = children(n);
    kids.iter().enumerate().any(|(at, child)| {
        if kind(child) == NodeKind::Comment && s(child, "form") == Some("line") {
            !is_break(kids.get(at + 1))
        } else {
            loses_closer(child)
        }
    })
}

/// C2-B-024: line comments at the end of a line block write below its content.
pub(in crate::write::check) fn written_children(e: N<'_>) -> Vec<N<'_>> {
    let mut kids = refs(children(e));
    if kind(e) == NodeKind::Line {
        while kids.len() > 1
            && kids
                .last()
                .is_some_and(|n| kind(*n) == NodeKind::Comment && s(*n, "form") == Some("line"))
        {
            kids.pop();
        }
    }
    kids
}
