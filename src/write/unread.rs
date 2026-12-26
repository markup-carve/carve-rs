//! The node an unread group reports (C2-W-011, C2-W-124).

use super::node::{self, children, kind, text};
use super::state::{Writer, lose_compared};
use super::writer_equal;
use crate::ast::NodeKind;
use crate::view::{Arr, V};

/// C2-W-011: a block that the rounds let pass and that reads back as another tree is reported.
/// `parsed` is the last read-back parse of the group.
pub(super) fn report_unread(w: &mut Writer<'_>, group: Arr<'_>, parsed: Option<V<'_>>) {
    let parsed: Arr<'_> = parsed.map_or_else(Arr::empty, children);
    let unread = (0..group.len().max(parsed.len())).find(|&at| {
        !matches!((parsed.get(at), group.get(at)), (Some(block), Some(e)) if writer_equal(w, e, block))
    });
    let Some(at) = unread else { return };
    let Some(n) = group.get(at.min(group.len().saturating_sub(1))) else {
        return;
    };
    let n = parsed.get(at).map_or(n, |block| unread_node(w, n, block));
    lose_compared(w, n);
}

/// The first child or title node of `expected` that does not read back as its place in `actual`, at any depth
/// (C2-W-124).
fn unread_node<'t>(w: &Writer<'_>, expected: V<'t>, actual: V<'_>) -> V<'t> {
    let (mut node, mut read) = (expected, Some(actual));
    while let Some(r) = read.filter(|r| kind(*r) == kind(node)) {
        let mut slots = Vec::new();
        node::for_each_slot(r, false, &mut |kids, step, _| {
            slots.push((step.to_string(), kids));
        });
        let mut next = None;
        node::for_each_slot(node, false, &mut |kids, step, _| {
            if next.is_some() {
                return;
            }
            let read_kids = slots.iter().find(|(s, _)| s == step).map(|(_, k)| *k);
            // Where the parse joined the slot into one text, no single child is the node that did not read back.
            let joined = read_kids.filter(|k| k.len() == 1).and_then(Arr::first);
            if let Some(joined) = joined.filter(|t| kids.len() > 1 && kind(*t) == NodeKind::Text) {
                next = Some(missing_break(w, kids, joined).map(|lost| (lost, None)));
                return;
            }
            next = kids.iter().enumerate().find_map(|(at, child)| {
                let candidate = read_kids.and_then(|k| k.get(at));
                if candidate.is_some_and(|c| writer_equal(w, child, c)) {
                    return None;
                }
                if let Some(wrapper) = kids.get(at + 1)
                    && super::check::has_no_spelling(w, wrapper)
                    && candidate.is_some_and(|read| joined_prefix(child, read))
                {
                    return Some(Some((wrapper, None)));
                }
                Some(Some((child, candidate)))
            });
        });
        let Some(Some((child, candidate))) = next else {
            break;
        };
        node = child;
        read = candidate;
    }
    node
}

/// C2-W-124: the first unreported break between texts that `read` starts with, which one text cannot hold.
fn missing_break<'t>(w: &Writer<'_>, kids: Arr<'t>, read: V<'_>) -> Option<V<'t>> {
    let is_break = |node: &V<'_>| matches!(kind(*node), NodeKind::SoftBreak | NodeKind::HardBreak);
    let is_plain = |node: V<'_>| kind(node) == NodeKind::Text || is_break(&node);
    if !kids.iter().all(is_plain) {
        return None;
    }
    let mut written = kids
        .iter()
        .filter(|node| !is_break(node))
        .flat_map(|node| text(node).chars().filter(|c| !c.is_whitespace()));
    let mut found = text(read).chars().filter(|c| !c.is_whitespace());
    if !found.all(|c| written.next() == Some(c)) {
        return None;
    }
    kids.iter().find(|node| is_break(node) && !w.is_lost(*node))
}

/// C2-A-040 and C2-A-175: text beside a flattened wrapper can read back
/// as the start of a longer run. The wrapper is the missing node.
fn joined_prefix(child: V<'_>, read: V<'_>) -> bool {
    node::joinable_texts(child, read)
        && text(read).len() > text(child).len()
        && text(read).starts_with(text(child))
}
