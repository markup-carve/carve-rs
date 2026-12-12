//! Bracket scans shared by the Stage B candidate and bounded depth rescue.

use super::super::check::{Check, escape_at};
use super::super::node::{N, children, id, text};
use super::super::state::Writer;
use crate::ast::NodeKind;
use crate::view::Arr;
use crate::write::node::kind;
use std::collections::HashSet;

/// A caret escape right behind a literal opening brace moves to that brace,
/// unless the caret starts an inline note.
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
}

/// A backtick behind a reported opener keeps the case-six escape; otherwise
/// the next comparison decides whether the dependent repair is still needed.
pub(super) fn drop_behind_except_backticks(check: &mut Check<'_>) {
    let tick_construct = check
        .constructs
        .iter()
        .any(|(node, at)| text(*node).as_bytes().get(*at) == Some(&b'`'));
    let reported_in: HashSet<usize> = check.constructs.iter().map(|(n, _)| id(*n)).collect();
    let braced_in: HashSet<usize> = check
        .constructs
        .iter()
        .filter(|(node, at)| text(*node).as_bytes().get(*at) == Some(&b'{'))
        .map(|(node, _)| id(*node))
        .collect();
    let marked_in: HashSet<usize> = check
        .constructs
        .iter()
        .filter(|(node, at)| text(*node).as_bytes().get(*at) != Some(&b'{'))
        .map(|(node, _)| id(*node))
        .collect();
    for ((node, at), owner) in check.behind.clone() {
        let backtick = check.escapes.iter().any(|(entry, offset)| {
            id(*entry) == node && *offset == at && text(*entry).as_bytes().get(at) == Some(&b'`')
        });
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
        if (!tick_construct || !backtick) && fixes_owner {
            check.drop_escapes(node, at);
        }
    }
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
        if kind(node) == NodeKind::Text && escaped.contains(&id(node)) {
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
                    if pair == [mark, b'}'] && escape_at(w, check, node, at) {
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
            count += text(node).bytes().filter(|&byte| byte == b'[').count();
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

/// A formed mark can split a bracket run into several text nodes. The kind shortcut must
/// span those nodes when a bracket inside the mark contributes to the reported opener.
fn contains_bracket_mark(group: Arr<'_>) -> bool {
    let mut pending: Vec<_> = group.iter().collect();
    while let Some(node) = pending.pop() {
        if matches!(kind(node), NodeKind::Strong | NodeKind::Emphasis)
            && children(node)
                .iter()
                .all(|child| kind(child) == NodeKind::Text)
            && children(node).iter().any(|child| text(child).contains('['))
        {
            return true;
        }
        super::super::node::for_each_slot(node, false, &mut |slot, _, _| {
            pending.extend(slot.iter());
        });
    }
    false
}

fn is_text_leaf(kind: NodeKind) -> bool {
    matches!(
        kind,
        NodeKind::Paragraph
            | NodeKind::CellParagraph
            | NodeKind::Heading
            | NodeKind::Caption
            | NodeKind::DefinitionTerm
            | NodeKind::Line
            | NodeKind::TableCell
    )
}

/// Only a leaf containing a reported bracket may take the whole-leaf kind candidate. A group can
/// contain several paragraphs, and an escape in one does not give a kind to the others.
pub(super) fn capped_bracket_leaves<'t>(
    group: Arr<'t>,
    reported: &[(N<'t>, usize)],
) -> Vec<Arr<'t>> {
    let targets: HashSet<_> = reported
        .iter()
        .filter(|(node, at)| text(*node).as_bytes().get(*at) == Some(&b'['))
        .map(|(node, _)| id(*node))
        .collect();
    if targets.is_empty() {
        return Vec::new();
    }
    let mut leaves = Vec::new();
    let mut seen = HashSet::new();
    let mut pending: Vec<_> = group.iter().map(|node| (node, None)).collect();
    while let Some((node, parent)) = pending.pop() {
        let leaf = if is_text_leaf(kind(node)) {
            Some(node)
        } else {
            parent
        };
        if kind(node) == NodeKind::Text
            && targets.contains(&id(node))
            && let Some(owner) = leaf
            && seen.insert(id(owner))
            && contains_bracket_mark(children(owner))
        {
            leaves.push(children(owner));
        }
        super::super::node::for_each_slot(node, false, &mut |slot, _, _| {
            pending.extend(slot.iter().map(|child| (child, leaf)));
        });
    }
    leaves
}

struct BracketRun<'t> {
    first: (N<'t>, usize),
    last: (N<'t>, usize),
    reported: bool,
}

pub(super) fn bracket_reports(reported: &[(N<'_>, usize)]) -> HashSet<(usize, usize)> {
    reported.iter().map(|(node, at)| (id(*node), *at)).collect()
}

pub(super) fn escape_all_text_brackets<'t>(
    w: &mut Writer<'t>,
    group: Arr<'t>,
    reported: &HashSet<(usize, usize)>,
) {
    let mut pending: Vec<Option<N<'t>>> = group.iter().rev().map(Some).collect();
    let mut run: Option<BracketRun<'t>> = None;
    let mut rightmost = None;
    while let Some(entry) = pending.pop() {
        let Some(node) = entry else {
            finish_bracket_run(w, &mut run, &mut rightmost);
            continue;
        };
        if kind(node) != NodeKind::Text {
            finish_bracket_run(w, &mut run, &mut rightmost);
            let mut slots = Vec::new();
            super::super::node::for_each_slot(node, false, &mut |children, _, _| {
                slots.push(children);
            });
            for slot in slots.into_iter().rev() {
                pending.push(None);
                pending.extend(slot.iter().rev().map(Some));
            }
            continue;
        }
        for (at, &byte) in text(node).as_bytes().iter().enumerate() {
            if byte == b'[' {
                let is_reported = reported.contains(&(id(node), at));
                if let Some(current) = &mut run {
                    current.last = (node, at);
                    current.reported |= is_reported;
                } else {
                    run = Some(BracketRun {
                        first: (node, at),
                        last: (node, at),
                        reported: is_reported,
                    });
                }
            } else {
                finish_bracket_run(w, &mut run, &mut rightmost);
            }
        }
    }
    finish_bracket_run(w, &mut run, &mut rightmost);
    if let Some(BracketRun {
        last: (node, at), ..
    }) = rightmost
    {
        w.add_escape(node, at);
    }
}

fn finish_bracket_run<'t>(
    w: &mut Writer<'t>,
    run: &mut Option<BracketRun<'t>>,
    rightmost: &mut Option<BracketRun<'t>>,
) {
    let Some(current) = run.take() else {
        return;
    };
    let (first, first_at) = current.first;
    let (last, last_at) = current.last;
    w.add_escape(first, first_at);
    if current.reported && (id(first) != id(last) || first_at != last_at) {
        *rightmost = Some(current);
    }
}

pub(super) fn capped(group: Arr<'_>) -> Vec<(N<'_>, usize)> {
    let mut out = Vec::new();
    let mut pending: Vec<_> = group.iter().collect();
    while let Some(node) = pending.pop() {
        if kind(node) == NodeKind::Text {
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
