//! The nodes of a tree that its source holds, in document order.

use super::cell_forms::{fallback_of, is_qualified};
use crate::ast::NodeKind;
use crate::hash::{AddrMap, AddrSet};
use crate::view::V;
use crate::write::node::{for_each_slot, id, is_inline_parent, kind};
use crate::write::source_places::is_written;

/// The nodes that the source of `node` holds: an extension writes its source, or its fallback where it is one of `lost`.
fn written_children<'t>(node: V<'t>, lost: &AddrSet<usize>, out: &mut Vec<V<'t>>) {
    if is_qualified(node) {
        if lost.contains(&id(node)) {
            out.extend(fallback_of(node));
        }
    } else if kind(node) != NodeKind::Include {
        let own = kind(node);
        for_each_slot(node, false, &mut |nodes, step, _| {
            if is_written(own, step, false) {
                out.extend(nodes);
            }
        });
    }
}

/// `root` and the nodes below it that its source holds, in document order, with the node above each in `above`.
pub(super) fn placed_nodes<'t>(
    root: V<'t>,
    lost: &AddrSet<usize>,
    above: &mut AddrMap<usize, usize>,
) -> Vec<V<'t>> {
    let mut found = Vec::new();
    let mut pending = vec![root];
    let mut children = Vec::new();
    while let Some(node) = pending.pop() {
        found.push(node);
        written_children(node, lost, &mut children);
        above.extend(children.iter().map(|child| (id(*child), id(node))));
        pending.extend(children.drain(..).rev());
    }
    found
}

pub(super) fn written_nodes<'t>(root: V<'t>, lost: &AddrSet<usize>) -> Vec<V<'t>> {
    placed_nodes(root, lost, &mut AddrMap::default())
}

/// The blocks of `root` that its source holds, without those below a table, in document order.
pub(super) fn written_blocks<'t>(root: V<'t>, lost: &AddrSet<usize>) -> Vec<V<'t>> {
    let mut found = Vec::new();
    let mut pending = vec![root];
    let mut children = Vec::new();
    while let Some(node) = pending.pop() {
        found.push(node);
        if kind(node) != NodeKind::Table && !is_inline_parent(node) {
            written_children(node, lost, &mut children);
            pending.extend(children.drain(..).rev());
        }
    }
    found
}
