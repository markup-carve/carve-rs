//! The walk to the extensions of a tree whose source forms are compared as core nodes.

use crate::ast::NodeKind;
use crate::view::V;
use crate::write::node::{for_each_slot, kind};

/// Whether [`visit_sources`] meets an extension below `node`.
pub(super) fn holds_extension(node: V<'_>) -> bool {
    let mut pending: Vec<V<'_>> = node
        .as_array()
        .map_or_else(|| vec![node], |nodes| nodes.iter().collect());
    while let Some(node) = pending.pop() {
        match kind(node) {
            NodeKind::BlockExtension | NodeKind::InlineExtension => return true,
            NodeKind::Text => {}
            _ => for_each_slot(node, false, &mut |nodes, _, _| {
                pending.extend(nodes.iter().filter(|child| kind(*child) != NodeKind::Text));
            }),
        }
    }
    false
}

/// C2-A-024: source replacement follows declared child slots. An opaque
/// property can look exactly like a node without being part of the tree.
pub(super) fn visit_sources(
    node: V<'_>,
    path: &mut String,
    replace: &mut impl FnMut(V<'_>, &str) -> bool,
) {
    use std::fmt::Write as _;
    let len = path.len();
    if let Some(nodes) = node.as_array() {
        for (index, child) in nodes.iter().enumerate() {
            let _ = write!(path, "/{index}");
            visit_sources(child, path, replace);
            path.truncate(len);
        }
    } else if !replace(node, path) {
        for_each_slot(node, false, &mut |nodes, step, single| {
            for (index, child) in nodes.iter().enumerate() {
                let _ = write!(path, "/{step}");
                if !single {
                    let _ = write!(path, "/{index}");
                }
                visit_sources(child, path, replace);
                path.truncate(len);
            }
        });
    }
}
