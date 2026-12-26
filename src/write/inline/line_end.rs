//! A no-break space and a CR at a line end, neither of which has a spelling there.

use super::{Arr, IN_CELL, N, NodeKind, V, Writer, id, kind, lose, text};
use crate::write::node::{descendants, is};
use std::collections::HashSet;

const UNSPELLED_SPACE: &str = "\u{a0}";

fn unspelled_space(w: &mut Writer<'_>, node: V<'_>) -> String {
    w.sources.line_ends.insert(id(node));
    lose(w, node, None);
    UNSPELLED_SPACE.into()
}

/// C2-W-016, C2-W-022: `nodes[at]` is a no-break space, and only a CR stands between it and the line end, where the CR
/// has no spelling, so the space ends the line. In a cell the closing pipe follows the CR.
pub(super) fn loses_last_cr(nodes: &[N<'_>], at: usize, flags: u32) -> bool {
    flags & IN_CELL == 0
        && is(nodes.get(at).copied(), NodeKind::NonBreakingSpace)
        && nodes.get(at + 1).is_some_and(|&cr| {
            kind(cr) == NodeKind::Text && text(cr).trim_matches([' ', '\t']) == "\r"
        })
}

/// Before a soft break or at the end of the content, the form of a no-break space that ends the line, or of the CR
/// behind one.
pub(super) fn line_end_space(
    w: &mut Writer<'_>,
    nodes: &[N<'_>],
    at: usize,
    flags: u32,
) -> Option<String> {
    let &node = nodes.get(at)?;
    let ends_content = |at: usize| {
        w.sources.last_space.is_some()
            && nodes
                .get(at)
                .is_some_and(|space| w.sources.last_space == Some(id(*space)))
    };
    let ends_line = |at: usize| is(nodes.get(at).copied(), NodeKind::SoftBreak);
    match kind(node) {
        NodeKind::NonBreakingSpace
            if ends_content(at)
                || ends_line(at + 1)
                || (ends_line(at + 2) && loses_last_cr(nodes, at, flags)) =>
        {
            Some(unspelled_space(w, node))
        }
        NodeKind::Text
            if at > 0
                && (ends_line(at + 1) || ends_content(at - 1))
                && loses_last_cr(nodes, at - 1, flags) =>
        {
            Some(lost_cr(w, node))
        }
        _ => None,
    }
}

fn lost_cr(w: &mut Writer<'_>, node: V<'_>) -> String {
    w.sources.line_ends.insert(id(node));
    lose(w, node, Some("value"));
    String::new()
}

/// `nodes` as their spelling reads back: without the text of each CR that [`line_end_space`] left out, and with text for
/// the no-break space that ends a line.
pub(in crate::write) fn with_read_line_ends<'n, 't>(
    w: &mut Writer<'t>,
    nodes: &'n [N<'t>],
) -> std::borrow::Cow<'n, [N<'t>]> {
    let ends = |w: &Writer<'t>, node: N<'t>| w.sources.line_ends.contains(&id(node));
    if w.sources.line_ends.is_empty() || !nodes.iter().any(|&node| ends(w, node)) {
        return nodes.into();
    }
    let mut read = Vec::with_capacity(nodes.len());
    for &node in nodes {
        if !ends(w, node) {
            read.push(node);
        } else if kind(node) == NodeKind::NonBreakingSpace {
            let space = w.stand_in(node, "line-end", UNSPELLED_SPACE);
            w.sources.read_ends.insert(id(space));
            read.push(space);
        }
    }
    read.into()
}

/// C2-W-117: a candidate that reads back takes the losses of its `group` back, all behind `reported`. The line ends it
/// lost are lost in every spelling, so they are reported again.
pub(in crate::write) fn report_line_ends(w: &mut Writer<'_>, group: Arr<'_>, reported: usize) {
    if w.sources.line_ends.is_empty() {
        return;
    }
    let mut nodes = Vec::new();
    for node in group {
        descendants(node, &mut nodes);
    }
    let known: HashSet<_> =
        w.sp.losses
            .get(reported..)
            .unwrap_or_default()
            .iter()
            .filter_map(|loss| loss.node)
            .collect();
    nodes.retain(|n| w.sources.line_ends.contains(&id(*n)) && !known.contains(&id(*n)));
    for node in nodes {
        w.sp.lost.remove(id(node));
        lose(w, node, (kind(node) == NodeKind::Text).then_some("value"));
    }
}
