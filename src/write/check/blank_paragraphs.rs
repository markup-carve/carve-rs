//! C2-W-016, C2-W-124: a paragraph of soft breaks, of empty texts or of one CR is written as blank lines, which take no
//! block of the parse. A difference behind it is found only where the blocks below meet their own parse (C2-W-088).

use super::super::attrs::plain_block;
use super::super::node::{N, children, text};
use super::super::state::Writer;
use super::{Check, RepairProcedure, lose_value, past_blanks};
use crate::ast::NodeKind;
use crate::view::V;
use crate::write::node::kind;

/// A paragraph made solely of a CR joins the line ending (C2-W-016).
/// Its successor still owns the next actual block.
pub(super) fn disappears_at_lf(node: V<'_>) -> bool {
    kind(node) == NodeKind::Paragraph
        && children(node)
            .single()
            .is_some_and(|n| kind(n) == NodeKind::Text && text(n) == "\r")
}

/// Whether `node` holds soft breaks and empty texts alone.
fn holds_only_breaks(node: V<'_>) -> bool {
    let is_blank = |n| match kind(n) {
        NodeKind::SoftBreak => true,
        NodeKind::Text => text(n).is_empty(),
        _ => false,
    };
    kind(node) == NodeKind::Paragraph
        && plain_block(node).is_empty()
        && !children(node).is_empty()
        && children(node).iter().all(is_blank)
}

/// Whether every line of `node` holds one CR.
fn holds_only_crs(node: V<'_>) -> bool {
    let nodes = children(node);
    let is_cr = |n| kind(n) == NodeKind::Text && text(n).trim_start_matches([' ', '\t']) == "\r";
    kind(node) == NodeKind::Paragraph
        && plain_block(node).is_empty()
        && nodes.len() % 2 == 1
        && nodes.iter().enumerate().all(|(at, n)| match at % 2 {
            0 => is_cr(n),
            _ => kind(n) == NodeKind::SoftBreak,
        })
}

/// Whether `read` can be the block of a paragraph of CRs: a paragraph whose text opens with one.
fn opens_with_cr(read: V<'_>) -> bool {
    kind(read) == NodeKind::Paragraph
        && children(read)
            .first()
            .is_some_and(|n| kind(n) == NodeKind::Text && text(n).starts_with('\r'))
}

/// Whether `node` takes no block of the parse, which holds `read` in its place. `is_short`: the parse holds fewer blocks
/// than the tree. It can hold more where a line block ends early, so the count alone does not decide.
pub(super) fn takes_no_block(node: V<'_>, read: Option<V<'_>>, is_short: bool) -> bool {
    let is_other = is_short || !read.is_some_and(opens_with_cr);
    holds_only_breaks(node) || is_other && holds_only_crs(node)
}

/// Reports such a paragraph: each break, each empty text and each CR.
pub(super) fn lose_blank_paragraph<'t>(w: &Writer<'t>, c: &mut Check<'t>, node: N<'t>) {
    let nodes = children(node);
    if !holds_only_breaks(node) {
        for cr in nodes.iter().filter(|n| kind(*n) == NodeKind::Text) {
            lose_value(c, cr, past_blanks(text(cr), 0));
        }
        return;
    }
    let lost = nodes.iter().filter(|n| !w.is_lost(*n));
    if c.procedure == RepairProcedure::StageB {
        c.inline_context.lost_blanks = true;
        c.unread.extend(lost.map(|n| (n, None)));
    } else {
        c.losses.extend(lost.map(|n| (n, None)));
    }
}
