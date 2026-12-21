//! Loss reporting after all Stage B candidates have failed.

use super::super::node::id;
use super::super::report_unread;
use super::super::state::Writer;
use super::Check;
use crate::view::{Arr, V};

pub(super) fn report_losses<'t>(
    w: &mut Writer<'_>,
    group: Arr<'_>,
    bare: &Check<'t>,
    verified: &Check<'t>,
    _fallback: &Check<'t>,
    last: Option<V<'_>>,
    before: usize,
) {
    let relevant = if verified.losses.is_empty() {
        bare
    } else {
        verified
    };
    for (node, field) in &relevant.losses {
        if field.is_none() {
            let mut below = Vec::new();
            super::super::node::descendants(*node, &mut below);
            if below
                .iter()
                .any(|child| id(*child) != id(*node) && w.sp.lost.contains(&id(*child)))
            {
                continue;
            }
        }
        super::super::state::lose_at(
            w,
            node,
            field.as_deref(),
            relevant.value_at.get(&id(*node)).copied(),
        );
    }
    report_line_endings(w, group);
    super::backticks::report_backtick_losses(w, group, last);
    if w.sp.losses.len() == before {
        report_unread(w, group, last);
    }
}

/// C2-W-016: comparison can stop at the first missing line. A CR
/// immediately before each written LF is lost independently.
fn report_line_endings(w: &mut Writer<'_>, group: Arr<'_>) {
    use super::super::node::{children, is_break, kind, text};
    use crate::ast::NodeKind;
    if !w.lines.iter().any(|line| line.ends_with('\r')) {
        return;
    }
    let mut pending: Vec<_> = group.iter().collect();
    while let Some(node) = pending.pop() {
        let kids = children(node);
        if kind(node) != NodeKind::Paragraph {
            pending.extend(kids);
            continue;
        }
        for (index, child) in kids.iter().enumerate() {
            if kind(child) == NodeKind::Text
                && text(child).ends_with('\r')
                && (index + 1 == kids.len() || is_break(kids.get(index + 1)))
            {
                super::super::state::lose(w, child, Some("value"));
            }
        }
    }
}
