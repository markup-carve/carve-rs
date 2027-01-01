//! Attribute a joined backtick run to each structured sibling it absorbs.

use super::super::node::{children, for_each_slot, kind};
use super::super::state::{Writer, lose_compared};
use crate::ast::NodeKind;
use crate::view::{Arr, V};

pub(super) fn report_backtick_losses(w: &mut Writer<'_>, expected: Arr<'_>, parsed: Option<V<'_>>) {
    let Some(parsed) = parsed.filter(|_| holds_backtick_span(expected)) else {
        return;
    };
    let mut pending = paired(expected, children(parsed));
    while let Some((tree, read)) = pending.pop() {
        if kind(tree) != kind(read) {
            continue;
        }
        let mut read_slots = Vec::new();
        for_each_slot(read, false, &mut |slot, path, _| {
            read_slots.push((path.to_owned(), slot));
        });
        for_each_slot(tree, false, &mut |slot, path, _| {
            let read_slot = read_slots
                .iter()
                .find(|(name, _)| name == path)
                .map_or_else(Arr::empty, |(_, slot)| *slot);
            report_slot(w, slot, read_slot);
            pending.extend(paired(slot, read_slot));
        });
    }
}

fn holds_backtick_span(nodes: Arr<'_>) -> bool {
    let mut pending: Vec<_> = nodes.iter().collect();
    while let Some(node) = pending.pop() {
        if backtick_span(node) {
            return true;
        }
        for_each_slot(node, false, &mut |slot, _, _| pending.extend(slot.iter()));
    }
    false
}

fn paired<'a, 'b>(expected: Arr<'a>, parsed: Arr<'b>) -> Vec<(V<'a>, V<'b>)> {
    (0..expected.len().min(parsed.len()))
        .filter_map(|at| Some((expected.get(at)?, parsed.get(at)?)))
        .collect()
}

fn report_slot(w: &mut Writer<'_>, expected: Arr<'_>, parsed: Arr<'_>) {
    let spans: Vec<_> = expected
        .iter()
        .filter(|node| backtick_span(*node))
        .collect();
    if spans.len() < 2 {
        return;
    }
    let mut at = 0;
    for read in parsed.iter().filter(|node| backtick_span(*node)) {
        let Some(next) = spans
            .iter()
            .enumerate()
            .skip(at)
            .find_map(|(index, span)| (kind(*span) == kind(read)).then_some(index))
        else {
            continue;
        };
        for node in spans.get(at..next).unwrap_or_default() {
            lose_compared(w, *node);
        }
        at = next + 1;
    }
}

fn backtick_span(node: V<'_>) -> bool {
    matches!(
        kind(node),
        NodeKind::Code | NodeKind::Math | NodeKind::RawInline | NodeKind::LiteralInline
    )
}
