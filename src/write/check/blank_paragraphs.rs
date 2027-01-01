//! C2-W-016, C2-W-124: a paragraph of soft breaks or of one CR is written as blank lines, which take no block of the
//! parse. A difference behind it is found only where the blocks below meet their own parse (C2-W-088).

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

/// Whether `node` holds soft breaks and nothing else that is written.
fn holds_only_breaks(node: V<'_>) -> bool {
    let is_break = |n| kind(n) == NodeKind::SoftBreak;
    let is_empty = |n| kind(n) == NodeKind::Text && text(n).is_empty();
    kind(node) == NodeKind::Paragraph
        && plain_block(node).is_empty()
        && children(node).iter().any(is_break)
        && children(node).iter().all(|n| is_break(n) || is_empty(n))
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

/// Whether `node` takes no block of the parse, which holds `read` in its place. `is_short`: the parse holds fewer blocks
/// than the tree, so a paragraph of CRs did not become text of a block above.
pub(super) fn takes_no_block(node: V<'_>, read: Option<V<'_>>, is_short: bool) -> bool {
    let is_other = is_short || read.is_none_or(|read| kind(read) != NodeKind::Paragraph);
    holds_only_breaks(node) || is_other && holds_only_crs(node)
}

/// Reports the breaks of such a paragraph, and its first child where no child has a report yet, or its CRs.
pub(super) fn lose_blank_paragraph<'t>(w: &Writer<'t>, c: &mut Check<'t>, node: N<'t>) {
    if !holds_only_breaks(node) {
        for cr in children(node).iter().filter(|n| kind(*n) == NodeKind::Text) {
            lose_value(c, cr, past_blanks(text(cr), 0));
        }
        return;
    }
    let is_reported = children(node).iter().any(|n| w.is_lost(n));
    let lost = children(node).iter().enumerate().filter(|(at, n)| {
        !w.is_lost(*n) && (kind(*n) == NodeKind::SoftBreak || *at == 0 && !is_reported)
    });
    if c.procedure == RepairProcedure::StageB {
        c.inline_context.lost_blanks = true;
        c.unread.extend(lost.map(|(_, n)| (n, None)));
    } else {
        c.losses.extend(lost.map(|(_, n)| (n, None)));
    }
}
