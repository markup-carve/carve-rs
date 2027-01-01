//! C2-W-016, C2-W-124: a paragraph of soft breaks, of empty texts or of one CR is written as blank lines, which take no
//! block of the parse. A difference behind it is found only where the blocks below meet their own parse (C2-W-088).

use super::super::attrs::plain_block;
use super::super::node::{N, children, text};
use super::super::state::Writer;
use super::{Check, RepairProcedure, lose_value, past_blanks, refs};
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

/// Whether the text `n` is one CR behind blanks at most.
fn is_cr(n: V<'_>) -> bool {
    kind(n) == NodeKind::Text && text(n).trim_start_matches([' ', '\t']) == "\r"
}

/// Whether every line of `node` is empty or holds one CR, and a line holds one.
pub(super) fn holds_cr_lines(node: V<'_>) -> bool {
    if kind(node) != NodeKind::Paragraph || !plain_block(node).is_empty() {
        return false;
    }
    let (mut found, mut line_has_cr) = (false, false);
    for n in children(node) {
        match kind(n) {
            NodeKind::SoftBreak => line_has_cr = false,
            NodeKind::Text if text(n).is_empty() => {}
            // A second CR of a line is content in front of the line ending.
            _ if line_has_cr || !is_cr(n) => return false,
            _ => (found, line_has_cr) = (true, true),
        }
    }
    found
}

/// Whether `read` can be the block of a paragraph of CRs: it starts with a CR and holds no other content, which would be
/// that of the next paragraph.
fn is_kept_cr(read: V<'_>) -> bool {
    holds_cr_lines(read)
        && children(read)
            .first()
            .is_some_and(|n| kind(n) == NodeKind::Text && text(n) == "\r")
}

/// Whether `node` takes no block of the parse, which holds `read` in its place. `is_short`: the parse holds fewer blocks
/// than the tree. It can hold more where a line block ends early, so the count alone does not decide.
pub(super) fn takes_no_block(node: V<'_>, read: Option<V<'_>>, is_short: bool) -> bool {
    let is_other = is_short || !read.is_some_and(is_kept_cr);
    holds_only_breaks(node) || is_other && holds_cr_lines(node)
}

/// Reports such a paragraph line by line: its CR, or each empty text of a line without one, and the break behind it.
pub(super) fn lose_blank_paragraph<'t>(w: &Writer<'t>, c: &mut Check<'t>, node: N<'t>) {
    let nodes = refs(children(node));
    let last_cr = nodes.iter().rposition(|n| is_cr(*n)).unwrap_or_default();
    let mut end = 0;
    for line in nodes.split(|n| kind(*n) == NodeKind::SoftBreak) {
        let cr = line.iter().copied().find(|n| is_cr(*n));
        if let Some(cr) = cr {
            lose_value(c, cr, past_blanks(text(cr), 0));
        } else {
            lose_nodes(w, c, line);
        }
        end += line.len();
        // The line ending between two lines of CRs goes with the CR in front of it.
        if cr.is_none() || end > last_cr {
            lose_nodes(w, c, nodes.get(end..=end).unwrap_or_default());
        }
        end += 1;
    }
}

fn lose_nodes<'t>(w: &Writer<'t>, c: &mut Check<'t>, nodes: &[N<'t>]) {
    if nodes.is_empty() {
        return;
    }
    let lost = nodes.iter().copied().filter(|n| !w.is_lost(*n));
    if c.procedure == RepairProcedure::StageB {
        c.inline_context.lost_blanks = true;
        c.unread.extend(lost.map(|n| (n, None)));
    } else {
        c.losses.extend(lost.map(|n| (n, None)));
    }
}
