//! Child traversal rules used by the unheld opener map.

use crate::ast::NodeKind;
use crate::write::check::refs;
use crate::write::node::{N, children, kind, s};

/// C2-W-069, C2-W-070: a paired emphasis or strong writes its nested content with paired flags.
pub(super) fn pair_flags(n: N<'_>, flags: u32) -> u32 {
    use crate::write::inline::{AT_PAIRED_END, IN_EMPHASIS, IN_STRONG};
    match kind(n) {
        NodeKind::Emphasis => (flags & !AT_PAIRED_END) | IN_EMPHASIS | AT_PAIRED_END,
        NodeKind::Strong => (flags & !AT_PAIRED_END) | IN_STRONG | AT_PAIRED_END,
        _ => flags,
    }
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
