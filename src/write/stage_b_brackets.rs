//! Bracket scans shared by the Stage B candidate and bounded depth rescue.

use super::super::check::{Check, escape_at};
use super::super::node::{N, children, id, text};
use super::super::state::Writer;
use crate::ast::NodeKind;
use crate::view::Arr;
use crate::write::grammar::byte;
use crate::write::node::kind;
use std::collections::HashSet;

/// A caret escape right behind a literal opening brace moves to that brace,
/// unless the caret starts an inline note.
pub(super) fn drop_literal_carets<'t>(w: &Writer<'t>, check: &mut Check<'t>) {
    // A reported caret kind applies to all of its potential openers.
    if check
        .constructs
        .iter()
        .any(|(node, at)| text(*node).as_bytes().get(*at) == Some(&byte::CARET))
    {
        return;
    }
    let before_caret: Vec<_> = check
        .escapes
        .iter()
        .copied()
        .filter_map(|(node, at)| {
            let value = text(node).as_bytes();
            at.checked_sub(1)
                .filter(|prev| {
                    value.get(*prev) == Some(&byte::LBRACE)
                        && value.get(at) == Some(&byte::CARET)
                        && value.get(at + 1) != Some(&byte::LBRACKET)
                })
                .map(|prev| (node, at, prev))
        })
        .collect();
    let mut literal = HashSet::new();
    for (node, at, prev) in before_caret {
        if escape_at(w, check, node, prev) {
            literal.insert((id(node), at));
        }
    }
    check.take_escapes_if(|node, at| literal.contains(&(id(node), at)));
}

/// A backtick behind a reported opener keeps the case-six escape; otherwise
/// the next comparison decides whether the dependent repair is still needed.
pub(super) fn drop_behind_except_backticks(check: &mut Check<'_>) {
    if check.behind.is_empty() {
        return;
    }
    let tick_construct = check
        .constructs
        .iter()
        .any(|(node, at)| text(*node).as_bytes().get(*at) == Some(&byte::TICK));
    let reported_in: HashSet<usize> = check.constructs.iter().map(|(n, _)| id(*n)).collect();
    let braced_in: HashSet<usize> = check
        .constructs
        .iter()
        .filter(|(node, at)| text(*node).as_bytes().get(*at) == Some(&byte::LBRACE))
        .map(|(node, _)| id(*node))
        .collect();
    let marked_in: HashSet<usize> = check
        .constructs
        .iter()
        .filter(|(node, at)| text(*node).as_bytes().get(*at) != Some(&byte::LBRACE))
        .map(|(node, _)| id(*node))
        .collect();
    let backticks: HashSet<_> = check
        .escapes
        .iter()
        .filter(|(node, at)| text(*node).as_bytes().get(*at) == Some(&byte::TICK))
        .map(|(node, at)| (id(*node), *at))
        .collect();
    let mut fixed = HashSet::new();
    for (&key, &owner) in &check.behind {
        // A kind reported elsewhere, such as a line kind on another line, leaves the node missing: its case-six
        // escape stays (carve-js#6456). Only a kind that opens inside the node repairs it in bulk (carve#7701).
        // A mark opened inside a deletion does not repair the deletion's later closer.
        // Only a braced opener there can change which `-}` closes that deletion.
        let fixes_deletion = holds_text(owner, &braced_in) && !holds_text(owner, &marked_in);
        let fixes_owner = if kind(owner) == NodeKind::Delete {
            fixes_deletion
        } else {
            holds_text(owner, &reported_in)
        };
        if (!tick_construct || !backticks.contains(&key)) && fixes_owner {
            fixed.insert(key);
        }
    }
    check.take_escapes_if(|node, at| fixed.contains(&(id(node), at)));
}

/// Whether `root` is one of the texts `texts` or holds one.
fn holds_text(root: N<'_>, texts: &HashSet<usize>) -> bool {
    let mut pending = vec![root];
    while let Some(node) = pending.pop() {
        if kind(node) == NodeKind::Text && texts.contains(&id(node)) {
            return true;
        }
        pending.extend(children(node).iter());
    }
    false
}

/// The forms `check` asks for, without those of a node with a text whose bracket or line opener takes a repair.
pub(super) fn unrepaired_forms<'t>(check: &Check<'t>) -> Vec<N<'t>> {
    if check.forms.is_empty() {
        return Vec::new();
    }
    let repaired: HashSet<_> = check
        .escapes
        .iter()
        .filter(|(node, at)| {
            text(*node).as_bytes().get(*at) == Some(&byte::LBRACKET)
                || check.line_escapes.contains(&(id(*node), *at))
        })
        .map(|(node, _)| id(*node))
        .collect();
    let mut forms = check.forms.clone();
    forms.retain(|node| !holds_repaired(*node, &repaired));
    forms
}

/// Whether a text below `root` is one of `repaired`.
fn holds_repaired(root: N<'_>, repaired: &HashSet<usize>) -> bool {
    if repaired.is_empty() {
        return false;
    }
    let mut pending: Vec<_> = children(root).iter().collect();
    while let Some(node) = pending.pop() {
        if kind(node) == NodeKind::Text && repaired.contains(&id(node)) {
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
        if kind(node) == NodeKind::Text {
            let value = text(node).as_bytes();
            for mark in marks {
                for (at, pair) in value.windows(2).enumerate() {
                    if pair == [mark, byte::RBRACE] && escape_at(w, check, node, at) {
                        check.closers.insert((id(node), at));
                    }
                }
            }
            continue;
        }
        let next =
            super::super::check::closing_mark(kind(node)).filter(|mark| !marks.contains(mark));
        super::super::node::for_each_slot(node, false, &mut |slot, _, _| {
            for child in slot {
                let mut inherited = marks.clone();
                if kind(child) != NodeKind::Text
                    && let Some(mark) = next
                {
                    inherited.push(mark);
                }
                pending.push((child, inherited));
            }
        });
    }
}

/// C2-I-118: whether the texts of the group hold as many `[` as the reader's depth cap, the least a capped
/// opener needs.
pub(super) fn reaches_cap(group: Arr<'_>) -> bool {
    let mut count = 0;
    let mut pending: Vec<_> = group.iter().collect();
    while let Some(node) = pending.pop() {
        if kind(node) == NodeKind::Text {
            count += text(node)
                .bytes()
                .filter(|&byte| byte == byte::LBRACKET)
                .count();
            if count >= crate::tables::INLINE_DEPTH {
                return true;
            }
            continue;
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
        if kind(node) == NodeKind::Text {
            let value = text(node).as_bytes();
            let mut run = 0;
            for (at, &byte) in value.iter().enumerate() {
                run = if byte == byte::LBRACKET { run + 1 } else { 0 };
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

pub(super) fn confirm_form_repairs(check: &mut Check<'_>, forms: &[N<'_>]) {
    let mut contents = HashSet::new();
    for &form in forms {
        contents.extend(
            children(form)
                .iter()
                .filter(|n| kind(*n) == NodeKind::Text)
                .map(id),
        );
    }
    check.trials.retain(|(n, at)| {
        !contents.contains(&id(*n)) || text(*n).as_bytes().get(*at) != Some(&byte::LBRACE)
    });
}
