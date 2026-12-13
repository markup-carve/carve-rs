//! C2-W-112: the first node of an adjacent code run carries the joined value.

use super::inline::joins_next_code;
use super::node::{for_each_slot, id, text};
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
            for (at, pair) in nodes.windows(2).enumerate() {
                let [first, second] = pair else { continue };
                if at > 0 && joins_next_code(&nodes, at - 1) {
                    continue;
                }
                if !joins_next_code(&nodes, at) {
                    continue;
                }
                if !nodes
                    .iter()
                    .skip(at)
                    .take_while(|node| kind(**node) == NodeKind::Code)
                    .any(|node| !text(*node).is_empty())
                {
                    continue;
                }
                if !w.sp.lost.contains(&id(*second)) {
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
