//! Bracket scans shared by the Stage B candidate and bounded depth rescue.

use super::super::check::Check;
use super::super::node::{N, children, id, text, ty};
use crate::view::Arr;
use std::collections::HashSet;

pub(super) fn repaired_below(check: &Check<'_>, root: N<'_>) -> bool {
    let escaped: HashSet<_> = check
        .escapes
        .iter()
        .filter(|(node, at)| text(*node).as_bytes().get(*at) == Some(&b'['))
        .map(|(node, _)| id(*node))
        .collect();
    if escaped.is_empty() {
        return false;
    }
    let mut pending: Vec<_> = children(root).iter().collect();
    while let Some(node) = pending.pop() {
        if ty(node) == "text" && escaped.contains(&id(node)) {
            return true;
        }
        super::super::node::for_each_slot(node, false, &mut |slot, _, _| {
            pending.extend(slot.iter());
        });
    }
    false
}

pub(super) fn capped(group: Arr<'_>) -> Vec<(N<'_>, usize)> {
    let mut out = Vec::new();
    let mut pending: Vec<_> = group.iter().collect();
    while let Some(node) = pending.pop() {
        if ty(node) == "text" {
            let value = text(node).as_bytes();
            let mut run = 0;
            for (at, &byte) in value.iter().enumerate() {
                run = if byte == b'[' { run + 1 } else { 0 };
                if run > 200 {
                    out.push((node, at));
                }
            }
            continue;
        }
        super::super::node::for_each_slot(node, false, &mut |slot, _, _| {
            pending.extend(slot.iter());
        });
    }
    out
}
