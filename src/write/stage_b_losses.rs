//! Loss reporting after all Stage B candidates have failed.

use super::super::node::{N, children, descendants, for_each_slot, id, kind, text};
use super::super::report_unread;
use super::super::state::Writer;
use super::Check;
use crate::ast::NodeKind;
use crate::hash::{AddrMap, AddrSet};
use crate::view::{Arr, V};
use std::cell::LazyCell;
use std::collections::HashMap;

pub(super) fn report_losses<'t>(
    w: &mut Writer<'_>,
    (doc, group): (N<'_>, Arr<'_>),
    bare: &Check<'t>,
    verified: &Check<'t>,
    last: Option<V<'_>>,
    before: usize,
) {
    // C2-W-117: a verified spelling that asks for nothing differs only at the losses its write reported, so what the
    // bare spelling loses says nothing about it.
    let explained = verified.asks_nothing() && w.sp.losses.len() > before;
    let relevant = if verified.losses.is_empty() && !explained {
        bare
    } else {
        verified
    };
    let surviving = shifted_values(w, group);
    let mut above_lost = AddrSet::default();
    let mut replaced = AddrMap::default();
    let read_back = LazyCell::new(|| marked_leaves_read_back(group, last));
    for (node, field) in &relevant.losses {
        if surviving.contains(&id(*node)) {
            continue;
        }
        if field.is_none() {
            // `report_line_ends` names the blanks of this text or this break.
            if w.sources.unread.contains_key(&id(*node)) {
                continue;
            }
            // A code span whose blank line was joined (C2-W-016) can still be lost itself.
            let holds_value = kind(*node) == NodeKind::Code;
            if (!holds_value && w.is_lost(*node)) || above_lost.contains(&id(*node)) {
                continue;
            }
            let stands = is_paragraph(*node) || (is_marked_leaf(*node) && *read_back);
            if is_above_lost(w, doc, (*node, stands)) {
                above_lost.insert(id(*node));
                lose_comments_in_front(w, *node, &mut replaced);
                continue;
            }
        }
        super::super::state::lose_at(
            w,
            node,
            field.as_deref(),
            relevant.value_at.get(&id(*node)).copied(),
        );
    }
    drop_replaced(w, before, &replaced);
    report_line_endings(w, group);
    super::backticks::report_backtick_losses(w, group, last);
    if only_line_ends_lost(w, group, before) {
        report_unread(w, group, last);
    }
}

/// C2-W-117: a line comment in front of the rows of a table stands in front of the table in the source. A loss in the table
/// does not explain that one, so each such comment is reported itself, without its fields. `replaced` gets the comments
/// that had losses, each with the count of the losses at its new report.
fn lose_comments_in_front(w: &mut Writer<'_>, node: V<'_>, replaced: &mut AddrMap<usize, usize>) {
    if kind(node) != NodeKind::Table {
        return;
    }
    for comment in comments_in_front(node) {
        if w.sp.lost.remove(id(comment)).is_some() {
            replaced.insert(id(comment), w.sp.losses.len());
        }
        super::super::state::lose(w, comment, None);
    }
}

/// Drops the losses that the later reports of the `replaced` comments cover, in one pass over the losses of the group,
/// which start at `before`.
fn drop_replaced(w: &mut Writer<'_>, before: usize, replaced: &AddrMap<usize, usize>) {
    if replaced.is_empty() {
        return;
    }
    let group = w.sp.losses.split_off(before);
    let is_replaced = |at: usize, node: Option<usize>| {
        let report = node.and_then(|node| replaced.get(&node));
        report.is_some_and(|report| at < *report)
    };
    let kept = (before..).zip(group);
    let kept = kept.filter(|(at, loss)| !is_replaced(*at, loss.node));
    w.sp.losses.extend(kept.map(|(_, loss)| loss));
}

/// The comments of `table` before its first row, also those inside a group of rows.
fn comments_in_front(table: V<'_>) -> Vec<V<'_>> {
    let mut comments = Vec::new();
    for child in children(table) {
        if kind(child) == NodeKind::Comment {
            comments.push(child);
            continue;
        }
        for entry in children(child) {
            if kind(entry) != NodeKind::Comment {
                return comments;
            }
            comments.push(entry);
        }
    }
    comments
}

/// Whether a loss below `node` explains the one of `node`: any where the node itself `stands` in the parse. Every group can
/// ask for the document `doc`, so none walks it again.
fn is_above_lost(w: &mut Writer<'_>, doc: N<'_>, (node, stands): (V<'_>, bool)) -> bool {
    if w.sp.lost.is_empty() && w.sources.unread.is_empty() {
        return false;
    }
    if id(node) == id(doc) {
        let below = w.below.document.get_or_insert_with(|| {
            let mut nodes = Vec::new();
            descendants(doc, &mut nodes);
            let ids = nodes.into_iter().map(id);
            ids.filter(|below| *below != id(doc)).collect()
        });
        return w.sp.lost.0.keys().any(|lost| below.contains(lost));
    }
    let is_lost = |child| w.is_lost(child) || w.sources.unread.contains_key(&id(child));
    let mut pending = vec![(node, stands)];
    while let Some((parent, in_lines)) = pending.pop() {
        let in_lines = in_lines || holds_lines(parent);
        let explains = |child| explains_loss_above(w, child) || (in_lines && is_lost(child));
        let mut found = false;
        for_each_slot(parent, false, &mut |slot, _, _| {
            found = found
                || slot
                    .iter()
                    .any(|child| id(child) != id(node) && explains(child));
            if !found {
                pending.extend(slot.iter().map(|child| (child, in_lines)));
            }
        });
        if found {
            return true;
        }
    }
    false
}

/// The losses below a node.
#[derive(Clone, Copy, Default)]
pub(super) struct Below {
    pub(super) any: bool,
    /// Whether one of them can be why the node did not read back.
    pub(super) explains: bool,
}

impl Below {
    /// The losses that the node above `node` finds below itself.
    pub(super) fn with(self, w: &Writer<'_>, node: V<'_>, is_lost: bool) -> Self {
        Self {
            any: self.any || is_lost,
            explains: self.explains || (is_lost && explains_loss_above(w, node)),
        }
    }

    /// Whether they make the loss of `node` above them no loss of its own.
    pub(super) fn covers(self, node: V<'_>) -> bool {
        self.explains || (self.any && is_paragraph(node))
    }
}

pub(super) fn below(node: V<'_>, within: &HashMap<usize, Below>) -> Below {
    let mut below = Below::default();
    for_each_slot(node, false, &mut |slot, _, _| {
        for loss in slot.iter().filter_map(|child| within.get(&id(child))) {
            below.any |= loss.any;
            below.explains |= loss.explains;
        }
    });
    below.explains |= below.any && holds_lines(node);
    below
}

pub(super) fn is_blank_text(node: V<'_>) -> bool {
    kind(node) == NodeKind::Text && text(node).trim_matches([' ', '\t']).is_empty()
}

/// C2-W-124: a paragraph needs no mark, so it reads back also where its content does not.
fn is_paragraph(node: V<'_>) -> bool {
    matches!(kind(node), NodeKind::Paragraph | NodeKind::CellParagraph)
}

fn is_marked_leaf(node: V<'_>) -> bool {
    matches!(kind(node), NodeKind::Heading | NodeKind::DefinitionTerm)
}

/// Whether the parse holds as many headings and terms as `group`.
fn marked_leaves_read_back(group: Arr<'_>, parsed: Option<V<'_>>) -> bool {
    let count = |nodes: Arr<'_>| {
        let mut below: Vec<_> = nodes.iter().collect();
        nodes.iter().for_each(|node| descendants(node, &mut below));
        below
            .into_iter()
            .filter(|node| is_marked_leaf(*node))
            .count()
    };
    parsed.is_some_and(|parsed| count(children(parsed)) == count(group))
}

/// C2-W-124: a line block has a line for each break in it, so any loss in a line can change how many there are.
fn holds_lines(node: V<'_>) -> bool {
    matches!(kind(node), NodeKind::Line | NodeKind::LineBlock)
}

/// Whether the loss of `node` can be why a node above it did not read back. A blank, a break that no spelling keeps and a
/// node that is written as its content are losses of their own (C2-W-117, C2-W-124).
fn explains_loss_above(w: &Writer<'_>, node: V<'_>) -> bool {
    w.sp.lost.contains(id(node))
        && !w.sources.is_never_read(id(node))
        && !is_blank_text(node)
        && !super::super::check::has_no_spelling(w, node)
}

/// Whether every loss behind `before` is a line end, which no spelling keeps and which says nothing about the round.
fn only_line_ends_lost(w: &Writer<'_>, group: Arr<'_>, before: usize) -> bool {
    let last = super::super::check::line_end_text(group.last())
        .filter(|last| super::super::node::text(last).ends_with('\r'))
        .map(id);
    let losses = w.sp.losses.get(before..).unwrap_or_default();
    losses.iter().all(|loss| {
        loss.node
            .is_some_and(|node| Some(node) == last || w.sources.is_never_read(node))
    })
}

/// C2-W-016: comparison can stop at the first missing line. A CR
/// immediately before each written LF is lost independently.
fn report_line_endings(w: &mut Writer<'_>, group: Arr<'_>) {
    use crate::ast::NodeKind;
    if !w.lines.iter().any(|line| line.ends_with('\r')) {
        return;
    }
    let mut pending: Vec<_> = group.iter().collect();
    while let Some(node) = pending.pop() {
        let kids = children(node);
        if kind(node) != NodeKind::Paragraph {
            pending.extend(kids);
            continue;
        }
        for (index, child) in kids.iter().enumerate() {
            if kind(child) == NodeKind::Text
                && text(child).ends_with('\r')
                && (index + 1 == kids.len()
                    || kids
                        .get(index + 1)
                        .is_some_and(|next| kind(next) == NodeKind::SoftBreak))
            {
                // The offset names the text of a joined run that holds the CR.
                let at = text(child).len() - 1;
                super::super::state::lose_at(w, child, Some("value"), Some(at));
            }
        }
    }
}

/// A line consisting only of a lone CR disappears in the read-back.
/// Compare the remaining plain lines against the written bytes, since
/// matching by child index then pairs each value with its successor.
fn shifted_values(w: &Writer<'_>, group: Arr<'_>) -> std::collections::HashSet<usize> {
    use crate::ast::NodeKind;
    let mut surviving = std::collections::HashSet::new();
    if !w.lines.iter().any(|line| line == "\r") || group.len() != 1 {
        return surviving;
    }
    let Some(node) = group.first().filter(|n| kind(*n) == NodeKind::Paragraph) else {
        return surviving;
    };
    let mut line = 0;
    for child in children(node) {
        match kind(child) {
            NodeKind::SoftBreak => line += 1,
            NodeKind::Text => {
                let value = text(child);
                if !value.ends_with('\r') && w.lines.get(line).is_some_and(|s| s == value) {
                    surviving.insert(id(child));
                }
            }
            _ => return std::collections::HashSet::new(),
        }
    }
    surviving
}
