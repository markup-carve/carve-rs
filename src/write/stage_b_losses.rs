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
    super::backticks::report_backtick_losses(w, group, last);
    if w.sp.losses.len() == before {
        report_unread(w, group, last);
    }
}
