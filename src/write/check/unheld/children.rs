//! Child traversal rules used by the unheld opener map.

use crate::ast::NodeKind;
use crate::write::check::{refs, texts_below};
use crate::write::grammar::ch;
use crate::write::node::{N, children, kind, s, text};

/// The flags the content of `n` is written with, by which the write recorded its spellings: C2-W-069, C2-W-070 for a
/// paired emphasis or strong.
pub(super) fn content_spelling_flags(n: N<'_>, flags: u32) -> u32 {
    use crate::write::inline::{AT_PAIRED_END, IN_BRACKET, IN_EMPHASIS, IN_STRONG};
    match kind(n) {
        NodeKind::Emphasis => (flags & !AT_PAIRED_END) | IN_EMPHASIS | AT_PAIRED_END,
        NodeKind::Strong => (flags & !AT_PAIRED_END) | IN_STRONG | AT_PAIRED_END,
        // With the paired end, a brace that ends a text below takes its backslash in the write of the map (C2-W-069).
        NodeKind::Link if flags & AT_PAIRED_END != 0 && ends_in_brace(n) => flags | IN_BRACKET,
        NodeKind::Link => (flags & !AT_PAIRED_END) | IN_BRACKET,
        _ => flags,
    }
}

/// Whether a text below `n` ends in an opening brace.
fn ends_in_brace(n: N<'_>) -> bool {
    texts_below(n)
        .iter()
        .any(|t| text(*t).ends_with(ch::LBRACE))
}

/// C2-B-024: line comments at the end of a line block write below its content.
pub(super) fn written_children(e: N<'_>) -> Vec<N<'_>> {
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
