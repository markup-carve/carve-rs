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

/// C2-X-023: an extension whose source failed readback writes its fallback.
/// During loss projection the writer's structure losses identify those nodes.
#[derive(Default)]
pub(in crate::write) struct InlineEdges {
    pub(in crate::write) rejected: super::AddrSet<usize>,
}

impl InlineEdges {
    fn content<'a>(&self, node: V<'a>) -> Option<Arr<'a>> {
        match kind(node) {
            NodeKind::SmallCaps => Some(children(node)),
            NodeKind::InlineExtension
                if s(node, "name").is_some_and(|name| name.contains('.'))
                    && (node.get("source").is_none()
                        || self.rejected.contains(&super::id(node))) =>
            {
                Some(crate::write::node::list(node, "fallback").unwrap_or_else(|| children(node)))
            }
            _ => None,
        }
    }

    /// An extension's suffix ends the run even when its fallback is empty.
    pub(in crate::write) fn transparent_children<'a>(&self, node: V<'a>) -> Option<Arr<'a>> {
        self.content(node).filter(|_| !has_suffix(node))
    }

    pub(in crate::write) fn first_content<'a>(&self, nodes: Arr<'a>) -> Option<V<'a>> {
        self.edge(nodes, Side::Start)
    }

    /// An empty wrapper leaves its neighbor at the edge. A suffix follows
    /// the fallback, so only its closing edge is necessarily the suffix.
    fn edge<'a>(&self, nodes: Arr<'a>, side: Side) -> Option<V<'a>> {
        for index in 0..nodes.len() {
            let at = match side {
                Side::Start => index,
                Side::End => nodes.len() - 1 - index,
            };
            let node = nodes.get(at)?;
            if invisible_text(node) || empty_pair(node) {
                continue;
            }
            let Some(items) = self.content(node) else {
                return Some(node);
            };
            let suffix = has_suffix(node);
            if suffix && matches!(side, Side::End) {
                return Some(node);
            }
            if let Some(inner) = self.edge(items, side) {
                return Some(inner);
            }
            if suffix {
                return Some(node);
            }
        }
        None
    }
}

fn has_suffix(node: V<'_>) -> bool {
    kind(node) == NodeKind::InlineExtension && text_suffix(node)
}

fn opening_space(value: &str) -> bool {
    value
        .chars()
        .next()
        .is_some_and(|ch| crate::chars::is_flank_space(ch) || crate::chars::is_joining(ch))
}

fn closing_space(value: &str) -> bool {
    value
        .chars()
        .next_back()
        .is_some_and(crate::chars::is_flank_space)
}

/// With one text child and no matching delimiter, only flanking can
/// require braces. No child list, nesting cache or wrapper walk is needed.
pub(super) fn plain_pair(node: V<'_>, mark: char) -> Option<bool> {
    let child = children(node)
        .single()
        .filter(|n| kind(*n) == NodeKind::Text)?;
    let value = text(child);
    if value.contains(mark) {
        return None;
    }
    Some(opening_space(value) || closing_space(value))
}

/// C2-W-069 with C2-I-047, C2-I-048 and C2-I-050 (carve#6482): a bare mark does not open before whitespace or a
/// joining character, nor close behind whitespace, so the form is braced before any repair round.
pub(super) fn edge_space(node: V<'_>) -> bool {
    let edges = InlineEdges::default();
    let nodes = children(node);
    let opens = edges.first_content(nodes).is_some_and(|n| match kind(n) {
        NodeKind::Text => opening_space(text(n)),
        NodeKind::SoftBreak | NodeKind::NonBreakingSpace => true,
        _ => false,
    });
    opens
        || edges.edge(nodes, Side::End).is_some_and(|n| match kind(n) {
            NodeKind::Text => closing_space(text(n)),
            NodeKind::SoftBreak | NodeKind::HardBreak | NodeKind::NonBreakingSpace => true,
            _ => false,
        })
}
