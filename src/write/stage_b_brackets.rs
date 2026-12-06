//! Bracket scans shared by the Stage B candidate and bounded depth rescue.

use super::super::check::{Check, escape_at};
use super::super::node::{N, children, id, text, ty};
use super::super::state::Writer;
use crate::view::Arr;
use std::collections::HashSet;

/// Once a literal opening brace takes its escape, the caret immediately
/// behind it is ordinary text unless that caret starts an inline note.
pub(super) fn drop_literal_carets<'t>(w: &Writer<'t>, check: &mut Check<'t>) {
    let before_caret: Vec<_> = check
        .escapes
        .iter()
        .copied()
        .filter_map(|(node, at)| {
            let value = text(node).as_bytes();
            at.checked_sub(1)
                .filter(|prev| {
                    value.get(*prev) == Some(&b'{')
                        && value.get(at) == Some(&b'^')
                        && value.get(at + 1) != Some(&b'[')
                })
                .map(|prev| (node, at, prev))
        })
        .collect();
    for (node, at, prev) in before_caret {
        if escape_at(w, check, node, prev) {
            check.drop_escapes(id(node), at);
        }
    }
    let escaped: HashSet<_> = check
        .escapes
        .iter()
        .filter(|(node, at)| text(*node).as_bytes().get(*at) == Some(&b'{'))
        .map(|(node, at)| (id(*node), *at))
        .collect();
    let redundant: Vec<_> = check
        .escapes
        .iter()
        .copied()
        .filter(|(node, at)| {
            let value = text(*node).as_bytes();
            value.get(*at) == Some(&b'^')
                && value.get(*at + 1) != Some(&b'[')
                && (at
                    .checked_sub(1)
                    .is_some_and(|prev| escaped.contains(&(id(*node), prev)))
                    || value.get(*at + 1) == Some(&b'{') && escaped.contains(&(id(*node), at + 1)))
        })
        .collect();
    for (node, at) in redundant {
        check.drop_escapes(id(node), at);
    }
}

/// A backtick behind a reported opener keeps the case-six escape; otherwise
/// the next comparison decides whether the dependent repair is still needed.
pub(super) fn drop_behind_except_backticks(check: &mut Check<'_>) {
    let tick_construct = check
        .constructs
        .iter()
        .any(|(node, at)| text(*node).as_bytes().get(*at) == Some(&b'`'));
    for (node, at) in check.behind.clone() {
        let backtick = check.escapes.iter().any(|(entry, offset)| {
            id(*entry) == node && *offset == at && text(*entry).as_bytes().get(at) == Some(&b'`')
        });
        if !tick_construct || !backtick {
            check.drop_escapes(node, at);
        }
    }
}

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

/// A closer inside nested paired content is a direct repair, not a kind.
pub(super) fn repair_nested_closers<'t>(w: &Writer<'t>, check: &mut Check<'t>, group: Arr<'t>) {
    if check.escapes.is_empty() {
        return;
    }
    let mut pending: Vec<_> = group.iter().map(|node| (node, Vec::<u8>::new())).collect();
    while let Some((node, marks)) = pending.pop() {
        if ty(node) == "text" {
            let value = text(node).as_bytes();
            for mark in marks {
                for (at, pair) in value.windows(2).enumerate() {
                    if pair == [mark, b'}'] && escape_at(w, check, node, at) {
                        check.closers.insert((id(node), at));
                    }
                }
            }
            continue;
        }
        let next = super::super::check::closing_mark(ty(node)).filter(|mark| !marks.contains(mark));
        super::super::node::for_each_slot(node, false, &mut |slot, _, _| {
            for child in slot {
                let mut inherited = marks.clone();
                if ty(child) != "text"
                    && let Some(mark) = next
                {
                    inherited.push(mark);
                }
                pending.push((child, inherited));
            }
        });
    }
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
