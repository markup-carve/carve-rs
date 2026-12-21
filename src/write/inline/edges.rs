//! Delimiter flanking depends on the children that reach the source.

use super::{Arr, NodeKind, V, attrs, children, kind, s, text};

#[derive(Clone, Copy)]
enum Side {
    Start,
    End,
}

pub(in crate::write) fn text_suffix(node: V<'_>) -> bool {
    attrs(node).is_some() || s(node, "lang").is_some()
}

pub(in crate::write) fn invisible_text(node: V<'_>) -> bool {
    kind(node) == NodeKind::Text && text(node).is_empty() && !text_suffix(node)
}

pub(in crate::write) fn empty_pair(node: V<'_>) -> bool {
    if kind(node) == NodeKind::Ruby {
        return crate::write::node::list(node, "pairs").is_none_or(Arr::is_empty);
    }
    super::grammar::delimiter(kind(node)).is_some()
        && children(node).is_empty()
        && !text_suffix(node)
}

/// Children written in place without an opener or suffix.
pub(in crate::write) fn transparent_children(node: V<'_>) -> Option<Arr<'_>> {
    match kind(node) {
        NodeKind::SmallCaps => Some(children(node)),
        NodeKind::InlineExtension
            if s(node, "name").is_some_and(|name| name.contains('.'))
                && node.get("source").is_none()
                && !text_suffix(node) =>
        {
            Some(crate::write::node::list(node, "fallback").unwrap_or_else(|| children(node)))
        }
        _ => None,
    }
}

/// C2-A-175: small caps contribute their children without delimiters.
/// An empty wrapper leaves its neighbor at the edge.
fn edge(nodes: Arr<'_>, side: Side) -> Option<V<'_>> {
    for index in 0..nodes.len() {
        let at = match side {
            Side::Start => index,
            Side::End => nodes.len() - 1 - index,
        };
        let node = nodes.get(at)?;
        if invisible_text(node) || empty_pair(node) {
            continue;
        }
        let Some(items) = transparent_children(node) else {
            return Some(node);
        };
        if let Some(inner) = edge(items, side) {
            return Some(inner);
        }
    }
    None
}

pub(in crate::write) fn first_visible(node: V<'_>) -> Option<V<'_>> {
    first_content(children(node))
}

pub(in crate::write) fn first_content(nodes: Arr<'_>) -> Option<V<'_>> {
    edge(nodes, Side::Start)
}

pub(in crate::write) fn last_visible(node: V<'_>) -> Option<V<'_>> {
    edge(children(node), Side::End)
}

/// C2-W-069 with C2-I-047, C2-I-048 and C2-I-050 (carve#6482): a bare mark does not open before whitespace or a
/// joining character, nor close behind whitespace, so the form is braced before any repair round.
pub(super) fn edge_space(node: V<'_>) -> bool {
    let opens = first_visible(node).is_some_and(|n| match kind(n) {
        NodeKind::Text => text(n)
            .chars()
            .next()
            .is_some_and(|ch| crate::chars::is_flank_space(ch) || crate::chars::is_joining(ch)),
        NodeKind::SoftBreak | NodeKind::NonBreakingSpace => true,
        _ => false,
    });
    opens
        || last_visible(node).is_some_and(|n| match kind(n) {
            NodeKind::Text => text(n)
                .chars()
                .next_back()
                .is_some_and(crate::chars::is_flank_space),
            NodeKind::SoftBreak | NodeKind::HardBreak | NodeKind::NonBreakingSpace => true,
            _ => false,
        })
}
