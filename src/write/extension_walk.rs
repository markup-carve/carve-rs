//! The walk to the extensions of a tree whose source forms are compared as core nodes.

use crate::ast::NodeKind;
use crate::view::{Arr, V};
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

/// A list of nodes that the walk is in, and its place in the tree.
struct OpenList<'t> {
    nodes: Arr<'t>,
    next: usize,
    /// The pointer step of the slot with its slash, empty for an array without one.
    step: String,
    /// Whether the slot holds one node and not a list.
    single: bool,
    /// The length of the path of the node that holds it.
    around: usize,
}

/// C2-A-024: source replacement follows declared child slots. An opaque
/// property can look exactly like a node without being part of the tree.
/// The open lists wait in a `Vec`: the tree of a chain of includes nests past the depth of one file.
pub(super) fn visit_sources(root: V<'_>, replace: &mut impl FnMut(V<'_>, &str) -> bool) {
    use std::fmt::Write as _;
    let mut path = String::new();
    let mut open = Vec::new();
    enter(root, &path, &mut open, replace);
    while let Some(list) = open.last_mut() {
        let Some(node) = list.nodes.get(list.next) else {
            open.pop();
            continue;
        };
        path.truncate(list.around);
        path.push_str(&list.step);
        if !list.single {
            let _ = write!(path, "/{}", list.next);
        }
        list.next += 1;
        enter(node, &path, &mut open, replace);
    }
}

/// Opens the lists in `node`, the first one last, where `replace` leaves it.
fn enter<'t>(
    node: V<'t>,
    path: &str,
    open: &mut Vec<OpenList<'t>>,
    replace: &mut impl FnMut(V<'_>, &str) -> bool,
) {
    let around = path.len();
    let list = |nodes, step: String, single| OpenList {
        nodes,
        next: 0,
        step,
        single,
        around,
    };
    if let Some(nodes) = node.as_array() {
        open.push(list(nodes, String::new(), false));
    } else if !replace(node, path) {
        let first = open.len();
        for_each_slot(node, false, &mut |nodes, step, single| {
            if !nodes.is_empty() {
                open.push(list(nodes, format!("/{step}"), single));
            }
        });
        if let Some(own) = open.get_mut(first..) {
            own.reverse();
        }
    }
}
