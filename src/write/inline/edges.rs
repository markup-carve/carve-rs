//! Delimiter flanking depends on the children that reach the source.

use super::{AddrSet, Arr, NodeKind, V, Writer, attrs, children, kind, s, text};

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

/// These atoms write their field directly, without opening delimiters.
fn bare_text(node: V<'_>) -> Option<&str> {
    match kind(node) {
        NodeKind::Text => Some(text(node)),
        NodeKind::CitationGroup => Some(s(node, "raw").unwrap_or("")),
        NodeKind::Abbreviation => Some(s(node, "key").unwrap_or("")),
        _ => None,
    }
}

fn bare_suffix(node: V<'_>) -> bool {
    kind(node) != NodeKind::CitationGroup && text_suffix(node)
}

fn empty_wrapper(node: V<'_>) -> bool {
    if kind(node) == NodeKind::Ruby {
        return crate::write::node::list(node, "pairs").is_none_or(Arr::is_empty);
    }
    super::grammar::delimiter(kind(node)).is_some()
        && children(node).is_empty()
        && !text_suffix(node)
}

/// C2-X-023: an extension whose source failed readback writes its fallback.
struct InlineEdges<'a> {
    rejected: &'a AddrSet<usize>,
}

impl<'w> InlineEdges<'w> {
    fn new(rejected: &'w AddrSet<usize>) -> Self {
        Self { rejected }
    }

    fn content<'a>(&self, node: V<'a>) -> Option<Arr<'a>> {
        match kind(node) {
            NodeKind::SmallCaps => Some(children(node)),
            // The first base precedes the opening parenthesis of the
            // annotation. Later pairs cannot affect either outer edge.
            NodeKind::Ruby => crate::write::node::list(node, "pairs")
                .and_then(Arr::first)
                .and_then(|pair| crate::write::node::list(pair, "base")),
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

    fn first_content<'a>(&self, nodes: Arr<'a>) -> Option<V<'a>> {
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
            if invisible_at(node, nodes.get(at + 1)) {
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

/// A pair written at the edge of a transparent wrapper sees the
/// neighbors outside that wrapper as well as its own siblings.
pub(super) fn flank_wrapper(w: &mut Writer<'_>, node: V<'_>, before: Option<char>, rest: &[V<'_>]) {
    let edges = InlineEdges::new(&w.sp.lost);
    let Some(content) = edges.content(node) else {
        return;
    };
    let first = before.and_then(|_| edges.first_content(content));
    let last = if rest.is_empty() || has_suffix(node) {
        None
    } else {
        edges.edge(content, Side::End)
    };
    if let Some(first) = first
        && let Some(mark) = super::grammar::bare_mark(kind(first))
    {
        // The outer writer sees a wrapper, so its post-write glue check
        // cannot brace this exposed opener (C2-W-069).
        if before == Some(mark) && w.form(first) == 0 {
            w.glued.insert(super::id(first));
            w.brace(first);
        } else {
            super::mark_form(w, first, mark, None, before);
        }
    }
    if let Some(last) = last
        && let Some(mark) = super::grammar::bare_mark(kind(last))
    {
        super::mark_form(w, last, mark, following(w, rest), None);
    }
}

/// The first visible character after the closer, including a bare atom
/// exposed by a transparent wrapper. A suffix ends the search.
pub(super) fn following(w: &Writer<'_>, nodes: &[V<'_>]) -> Option<char> {
    let edges = InlineEdges::new(&w.sp.lost);
    for (i, &node) in nodes.iter().enumerate() {
        if invisible_at(node, nodes.get(i + 1).copied()) {
            continue;
        }
        let visible = if let Some(content) = edges.content(node) {
            match edges.first_content(content) {
                Some(child) => child,
                None if has_suffix(node) => return None,
                None => continue,
            }
        } else {
            node
        };
        return bare_text(visible)?.chars().next();
    }
    None
}

fn invisible_at(node: V<'_>, next: Option<V<'_>>) -> bool {
    if empty_wrapper(node) {
        return true;
    }
    let Some(value) = bare_text(node).filter(|_| !bare_suffix(node)) else {
        return false;
    };
    // write_part_into trims a text before a soft break in every inline list.
    value.is_empty()
        || (kind(node) == NodeKind::Text
            && crate::write::node::is(next, NodeKind::SoftBreak)
            && super::trim_end(value).is_empty())
}

fn has_suffix(node: V<'_>) -> bool {
    kind(node) == NodeKind::Ruby || (kind(node) == NodeKind::InlineExtension && text_suffix(node))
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
    Some(opening_space(value) || (closing_space(value) && !bare_suffix(child)))
}

/// C2-W-069 with C2-I-047, C2-I-048 and C2-I-050 (carve#6482): a bare mark does not open before whitespace or a
/// joining character, nor close behind whitespace, so the form is braced before any repair round.
pub(super) fn edge_space(w: &Writer<'_>, node: V<'_>) -> bool {
    // paired_into has written the children and recorded their fallback choices.
    let edges = InlineEdges::new(&w.sp.lost);
    let nodes = children(node);
    let opens = edges.first_content(nodes).is_some_and(|n| match kind(n) {
        _ if bare_text(n).is_some_and(opening_space) => true,
        NodeKind::SoftBreak | NodeKind::NonBreakingSpace => true,
        _ => false,
    });
    opens
        || edges.edge(nodes, Side::End).is_some_and(|n| match kind(n) {
            _ if bare_text(n).is_some_and(closing_space) && !bare_suffix(n) => true,
            NodeKind::SoftBreak | NodeKind::HardBreak | NodeKind::NonBreakingSpace => true,
            _ => false,
        })
}
