//! Loss reporting after all Stage B candidates have failed.

use super::super::node::{
    N, children, descendants, for_each_slot, id, is_inline_parent, kind, s, text,
};
use super::super::report_unread;
use super::super::state::Writer;
use super::Check;
use crate::ast::NodeKind;
use crate::hash::{AddrMap, AddrSet};
use crate::view::{Arr, V};
use std::cell::LazyCell;

/// The bare and the verified check whose losses a group reports where its `fallback` is written.
pub(super) fn reported_checks<'c, 't>(
    bare: &'c Check<'t>,
    verified: &'c Check<'t>,
    fallback: &'c Check<'t>,
) -> (&'c Check<'t>, &'c Check<'t>) {
    // C2-W-117: what an earlier spelling lost reads back where the written one settles without it.
    if fallback.is_settled() && !fallback.losses.is_empty() {
        return (fallback, fallback);
    }
    // A repair can hide a loss from the rounds before the fallback.
    let hidden = bare.losses.is_empty() && verified.losses.is_empty();
    (bare, if hidden { fallback } else { verified })
}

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
    report_line_endings(w, group);
    super::backticks::report_backtick_losses(w, group, last);
    if only_line_ends_lost(w, group, before) {
        report_unread(w, group, last);
    }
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

pub(super) fn below(node: V<'_>, within: &AddrMap<usize, Below>) -> Below {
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

/// C2-W-016, C2-W-117: the comparison can stop in front of a CR that ends a written line. Each one is lost independently.
fn report_line_endings(w: &mut Writer<'_>, group: Arr<'_>) {
    if !w.lines.iter().any(|line| line.ends_with('\r')) {
        return;
    }
    let mut pending: Vec<_> = group.iter().collect();
    while let Some(node) = pending.pop() {
        // A cell has a rule of its own for the end of a line. A lost heading or wrapper takes its content with it.
        let is_content = is_inline_parent(node) && kind(node) != NodeKind::Paragraph;
        let is_lost = is_content && w.sp.lost.contains_place(id(node), None);
        if is_lost || kind(node) == NodeKind::CellParagraph || hides_children(node) {
            continue;
        }
        let kids = children(node);
        let is_leaf =
            matches!(kind(node), NodeKind::Paragraph | NodeKind::Line) || is_marked_leaf(node);
        for (index, child) in kids.iter().enumerate() {
            let next = kids.get(index + 1);
            // The closing mark of a wrapper stands behind its last text.
            let ends_line = next.map_or(is_leaf, |next| kind(next) == NodeKind::SoftBreak);
            if kind(child) != NodeKind::Text {
                pending.push(child);
            } else if ends_line && let Some(at) = end_cr(text(child)) {
                // The offset names the text of a joined run that holds the CR.
                super::super::state::lose_at(w, child, Some("value"), Some(at));
            }
        }
    }
}

/// Whether `node` is an extension that is written as its source form or its fallback.
fn hides_children(node: V<'_>) -> bool {
    let is_extension = matches!(
        kind(node),
        NodeKind::InlineExtension | NodeKind::LeafExtension
    );
    is_extension && s(node, "name").is_some_and(|name| name.contains('.'))
}

/// The offset of the CR that ends `value`, past the blanks that the end of a line drops.
fn end_cr(value: &str) -> Option<usize> {
    let line = value.trim_end_matches([' ', '\t']);
    line.ends_with('\r').then(|| line.len() - 1)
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
