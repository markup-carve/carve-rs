//! Loss reporting after all Stage B candidates have failed.

use super::super::node::{N, descendants, for_each_slot, id, kind};
use super::super::report_unread;
use super::super::state::Writer;
use super::Check;
use crate::ast::NodeKind;
use crate::hash::AddrSet;
use crate::view::{Arr, V};

pub(super) fn report_losses<'t>(
    w: &mut Writer<'_>,
    (doc, group): (N<'_>, Arr<'_>),
    bare: &Check<'t>,
    verified: &Check<'t>,
    last: Option<V<'_>>,
    before: usize,
) {
    // C2-W-117: a verified spelling that asks for nothing differs only at the losses its write reported, so what the
    // bare spelling loses says nothing about it.
    let explained = verified.asks_nothing() && w.sp.losses.len() > before;
    let relevant = if verified.losses.is_empty() && !explained {
        bare
    } else {
        verified
    };
    let surviving = shifted_values(w, group);
    let mut above_lost = AddrSet::default();
    for (node, field) in &relevant.losses {
        if surviving.contains(&id(*node)) {
            continue;
        }
        if field.is_none() {
            // A code span whose blank line was joined (C2-W-016) can still be lost itself.
            let holds_value = kind(*node) == NodeKind::Code;
            if (!holds_value && w.is_lost(*node)) || above_lost.contains(&id(*node)) {
                continue;
            }
            if is_above_lost(w, doc, *node) {
                above_lost.insert(id(*node));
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
    if only_line_ends_lost(w, group, before) {
        report_unread(w, group, last);
    }
}

/// Whether a node below `node` is lost. Every group can ask for the document `doc`, so none walks it again.
fn is_above_lost(w: &mut Writer<'_>, doc: N<'_>, node: V<'_>) -> bool {
    if w.sp.lost.is_empty() {
        return false;
    }
    if id(node) == id(doc) {
        let below = w.below.document.get_or_insert_with(|| {
            let mut nodes = Vec::new();
            descendants(doc, &mut nodes);
            let ids = nodes.into_iter().map(id);
            ids.filter(|below| *below != id(doc)).collect()
        });
        return w.sp.lost.0.keys().any(|lost| below.contains(lost));
    }
    let mut pending = vec![node];
    while let Some(parent) = pending.pop() {
        let mut found = false;
        for_each_slot(parent, false, &mut |slot, _, _| {
            found = found
                || slot
                    .iter()
                    .any(|child| id(child) != id(node) && w.is_lost(child));
            if !found {
                pending.extend(slot.iter());
            }
        });
        if found {
            return true;
        }
    }
    false
}

/// Whether every loss behind `before` is a line end, which no spelling keeps and which says nothing about the round.
fn only_line_ends_lost(w: &Writer<'_>, group: Arr<'_>, before: usize) -> bool {
    let last = super::super::check::line_end_text(group.last())
        .filter(|last| super::super::node::text(last).ends_with('\r'))
        .map(id);
    let losses = w.sp.losses.get(before..).unwrap_or_default();
    losses.iter().all(|loss| {
        loss.node
            .is_some_and(|node| Some(node) == last || w.sources.line_ends.contains(&node))
    })
}

/// C2-W-016: comparison can stop at the first missing line. A CR
/// immediately before each written LF is lost independently.
fn report_line_endings(w: &mut Writer<'_>, group: Arr<'_>) {
    use super::super::node::{children, kind, text};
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
                && (index + 1 == kids.len()
                    || kids
                        .get(index + 1)
                        .is_some_and(|next| kind(next) == NodeKind::SoftBreak))
            {
                super::super::state::lose(w, child, Some("value"));
            }
        }
    }
}

/// A line consisting only of a lone CR disappears in the read-back.
/// Compare the remaining plain lines against the written bytes, since
/// matching by child index then pairs each value with its successor.
fn shifted_values(w: &Writer<'_>, group: Arr<'_>) -> std::collections::HashSet<usize> {
    use super::super::node::{children, kind, text};
    use crate::ast::NodeKind;
    let mut surviving = std::collections::HashSet::new();
    if !w.lines.iter().any(|line| line == "\r") || group.len() != 1 {
        return surviving;
    }
    let Some(node) = group.first().filter(|n| kind(*n) == NodeKind::Paragraph) else {
        return surviving;
    };
    let mut line = 0;
    for child in children(node) {
        match kind(child) {
            NodeKind::SoftBreak => line += 1,
            NodeKind::Text => {
                let value = text(child);
                if !value.ends_with('\r') && w.lines.get(line).is_some_and(|s| s == value) {
                    surviving.insert(id(child));
                }
            }
            _ => return std::collections::HashSet::new(),
        }
    }
    surviving
}
