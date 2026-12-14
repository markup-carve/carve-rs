//! C2-W-112: the first node of an adjacent code run carries the joined value.

use super::inline::joins_next_code;
use super::node::{for_each_slot, has, id, text, ty};
use super::state::{Loss, Writer};
use crate::ast::NodeKind;
use crate::hash::AddrSet;
use crate::view::V;
use crate::write::node::kind;

/// A joined code run reads back with its first node carrying all values. The
/// later nodes lose their boundary; the carrier itself does not lose its kind.
pub(super) fn suppress_carrier_losses(w: &mut Writer<'_>, root: V<'_>) {
    if !w.sp.losses.iter().any(|loss| {
        loss.code == "structure-unspellable"
            && loss.message == "Carve source cannot spell a code node here"
    }) {
        return;
    }
    let mut carriers = AddrSet::default();
    let mut pending = vec![root];
    while let Some(parent) = pending.pop() {
        for_each_slot(parent, false, &mut |slot, _, _| {
            let nodes: Vec<_> = slot.iter().collect();
            report_empty_value_losses(w, &nodes);
            for (at, pair) in nodes.windows(2).enumerate() {
                let [first, second] = pair else { continue };
                if carrier_survives(w, &nodes, at, *second) {
                    carriers.insert(id(*first));
                }
            }
            pending.extend(nodes);
        });
    }
    if carriers.is_empty() {
        return;
    }
    w.sp.losses.retain(|loss| {
        loss.code != "structure-unspellable"
            || !loss.node.is_some_and(|node| carriers.contains(&node))
    });
    for carrier in carriers {
        w.sp.lost.remove(&carrier);
    }
}

fn report_empty_value_losses(w: &mut Writer<'_>, nodes: &[V<'_>]) {
    for pair in nodes.windows(2) {
        let [first, second] = pair else { continue };
        if kind(*first) != NodeKind::Code
            || kind(*second) != NodeKind::Code
            || !text(*first).is_empty()
            || !has(*first, "attrs")
        {
            continue;
        }
        if w.sp.losses.iter().any(|loss| {
            loss.node == Some(id(*first))
                && loss.code == "field-unspellable"
                && loss.step.as_deref() == Some("/attrs")
        }) && !w
            .sp
            .losses
            .iter()
            .any(|loss| loss.node == Some(id(*first)) && loss.step.as_deref() == Some("/value"))
        {
            w.sp.losses.push(Loss {
                code: "field-unspellable",
                message: format!(
                    "Carve source cannot spell field value of a {} node here",
                    ty(*first)
                ),
                node: Some(id(*first)),
                step: Some("/value".into()),
                at: None,
            });
        }
        // The following attribute suffix belongs to the later code node.
        // Even when it has the same spelling, it cannot preserve the first
        // node's attributes after that node's empty value absorbs its suffix.
        if has(*second, "attrs")
            && !w
                .sp
                .losses
                .iter()
                .any(|loss| loss.node == Some(id(*first)) && loss.step.as_deref() == Some("/attrs"))
        {
            w.sp.losses.push(Loss {
                code: "field-unspellable",
                message: format!(
                    "Carve source cannot spell field attrs of a {} node here",
                    ty(*first)
                ),
                node: Some(id(*first)),
                step: Some("/attrs".into()),
                at: None,
            });
        }
    }
}

fn carrier_survives(w: &Writer<'_>, nodes: &[V<'_>], at: usize, second: V<'_>) -> bool {
    if (at > 0 && joins_next_code(nodes, at - 1))
        || !joins_next_code(nodes, at)
        || !w.sp.lost.contains(&id(second))
    {
        return false;
    }
    let joined = nodes
        .iter()
        .skip(at)
        .take_while(|node| kind(**node) == NodeKind::Code)
        .map(|node| text(*node))
        .collect::<String>();
    !joined.is_empty() && !has_blank_line(&joined)
}

fn has_blank_line(value: &str) -> bool {
    value
        .split_terminator('\n')
        .skip(1)
        .any(|line| line.trim_matches([' ', '\t', '\r']).is_empty())
}
