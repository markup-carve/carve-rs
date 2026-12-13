//! C2-W-112: the first node of an adjacent code run carries the joined value.

use super::inline::joins_next_code;
use super::node::{for_each_slot, has, id, text, ty};
use super::state::Writer;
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
            for pair in nodes.windows(2) {
                let [first, second] = pair else { continue };
                if kind(*first) != NodeKind::Code
                    || kind(*second) != NodeKind::Code
                    || !text(*first).is_empty()
                    || !has(*first, "attrs")
                {
                    continue;
                }
                for loss in &mut w.sp.losses {
                    if loss.node == Some(id(*first))
                        && loss.code == "field-unspellable"
                        && loss.step.as_deref() == Some("/attrs")
                    {
                        loss.step = Some("/value".into());
                        loss.message = format!(
                            "Carve source cannot spell field value of a {} node here",
                            ty(*first)
                        );
                    }
                }
            }
            for (at, pair) in nodes.windows(2).enumerate() {
                let [first, second] = pair else { continue };
                if at > 0 && joins_next_code(&nodes, at - 1) {
                    continue;
                }
                if !joins_next_code(&nodes, at) {
                    continue;
                }
                if !w.sp.lost.contains(&id(*second)) {
                    continue;
                }
                let joined = nodes
                    .iter()
                    .skip(at)
                    .take_while(|node| kind(**node) == NodeKind::Code)
                    .map(|node| text(*node))
                    .collect::<String>();
                if has_blank_line(&joined) {
                    continue;
                }
                // An empty run after an attributed span still leaves its first
                // empty span in source; an entirely empty run does not.
                if joined.is_empty() && (at == 0 || !has(nodes[at - 1], "attrs")) {
                    continue;
                }
                carriers.insert(id(*first));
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

fn has_blank_line(value: &str) -> bool {
    value
        .split_terminator('\n')
        .skip(1)
        .any(|line| line.trim_matches([' ', '\t', '\r']).is_empty())
}
