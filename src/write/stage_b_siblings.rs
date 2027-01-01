//! Repairs for text pairs around following siblings.

use super::super::check::Check;
use super::super::node::{N, id, text};
use super::super::state::Writer;
use crate::ast::NodeKind;
use crate::hash::AddrSet;
use crate::view::Arr;
use crate::write::node::kind;
use std::collections::HashMap;

pub(super) fn repair_before_siblings<'t>(w: &Writer<'t>, check: &mut Check<'t>, group: Arr<'t>) {
    if check.before_node.is_empty() {
        return;
    }
    let held: AddrSet<_> = check.constructs.iter().map(|(node, _)| id(*node)).collect();
    let mut pairs = Vec::new();
    for node in group {
        collect_before_pairs(node, &mut pairs);
    }
    let positions: HashMap<_, _> = pairs
        .iter()
        .enumerate()
        .map(|(at, (node, _))| (id(*node), at))
        .collect();
    let mut next = HashMap::new();
    let mut successor = vec![None; pairs.len()];
    for at in (0..pairs.len()).rev() {
        let Some(&(node, kind)) = pairs.get(at) else {
            continue;
        };
        let Some(&mark) = text(node).as_bytes().last() else {
            continue;
        };
        let key = (mark, kind);
        if let Some(slot) = successor.get_mut(at) {
            *slot = next.get(&key).copied();
        }
        if !held.contains(&id(node)) {
            next.insert(key, node);
        }
    }
    for (node, _) in check.before_node.clone() {
        if !held.contains(&id(node)) {
            continue;
        }
        let Some(&at) = positions.get(&id(node)) else {
            continue;
        };
        let Some(next) = successor.get(at).copied().flatten() else {
            continue;
        };
        if let Some(last) = text(next).len().checked_sub(1) {
            super::super::check::escape_at(w, check, next, last);
        }
    }
}

fn collect_before_pairs<'t>(node: N<'t>, out: &mut Vec<(N<'t>, NodeKind)>) {
    super::super::node::for_each_slot(node, false, &mut |slot, _, _| {
        let children: Vec<_> = slot.iter().collect();
        for (at, &child) in children.iter().enumerate() {
            collect_before_pairs(child, out);
            if let Some(&following) = children.get(at + 1)
                && let Some(last) = super::super::check::last_text(Some(child))
            {
                out.push((last, kind(following)));
            }
        }
    });
}
