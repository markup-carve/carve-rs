//! Delimiter flanking depends on the children that reach the source.

use super::{Arr, NodeKind, V, Writer, attrs, children, id, kind, plain_block, s, text};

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

/// C2-X-023: flanking may ask about an extension before it is written.
/// Charge its readback once, and leave loss reporting to the actual write.
pub(super) fn inline_source(w: &mut Writer<'_>, node: V<'_>) -> Option<String> {
    let source = node
        .get("source")
        .filter(|src| s(*src, "form") == Some("inline"))?;
    let form = format!(
        ":{}[{}]",
        s(source, "name").unwrap_or(""),
        s(source, "body").unwrap_or("")
    );
    let accepted = if let Some(&known) = w.inline_sources.get(&id(node)) {
        known
    } else {
        let chunk = crate::write::check::Chunk::new(format!("{form}{}\n", plain_block(node)));
        let same = children(chunk.parse(w)).single().is_some_and(|p| {
            kind(p) == NodeKind::Paragraph
                && children(p).single().is_some_and(|x| {
                    crate::write::extension::source_core_equivalent(w, node, Some(x))
                })
        });
        w.inline_sources.insert(id(node), same);
        same
    };
    accepted.then_some(form)
}

struct InlineEdges<'a, 't> {
    writer: &'a mut Writer<'t>,
}

impl InlineEdges<'_, '_> {
    fn content<'a>(&mut self, node: V<'a>) -> Option<Arr<'a>> {
        match kind(node) {
            NodeKind::SmallCaps => Some(children(node)),
            // The first base precedes the opening parenthesis of the
            // annotation. Later pairs cannot affect either outer edge.
            NodeKind::Ruby => crate::write::node::list(node, "pairs")
                .and_then(Arr::first)
                .and_then(|pair| crate::write::node::list(pair, "base")),
            NodeKind::InlineExtension
                if s(node, "name").is_some_and(|name| name.contains('.'))
                    && inline_source(self.writer, node).is_none() =>
            {
                Some(crate::write::node::list(node, "fallback").unwrap_or_else(|| children(node)))
            }
            _ => None,
        }
    }

    fn first_content<'a>(&mut self, nodes: Arr<'a>) -> Option<V<'a>> {
        self.edge(nodes, Side::Start)
    }

    /// An empty wrapper leaves its neighbor at the edge. A suffix follows
    /// the fallback, so only its closing edge is necessarily the suffix.
    fn edge<'a>(&mut self, nodes: Arr<'a>, side: Side) -> Option<V<'a>> {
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
    let mut edges = InlineEdges { writer: w };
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
        let after = following(w, rest);
        super::mark_form(w, last, mark, after, None);
    }
}

/// The first visible character after the closer, including a bare atom
/// exposed by a transparent wrapper. A suffix ends the search.
pub(super) fn following(w: &mut Writer<'_>, nodes: &[V<'_>]) -> Option<char> {
    let mut edges = InlineEdges { writer: w };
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

/// C2-W-069 (carve#6469): a matching mark can join either delimiter.
/// The same visible edges determine flanking under C2-I-047 and C2-I-048.
pub(super) fn needs_braces(w: &mut Writer<'_>, node: V<'_>, mark: char) -> bool {
    let mut edges = InlineEdges { writer: w };
    let nodes = children(node);
    edges.first_content(nodes).is_some_and(|n| {
        matches!(kind(n), NodeKind::SoftBreak | NodeKind::NonBreakingSpace)
            || bare_text(n).is_some_and(|v| opening_space(v) || v.starts_with(mark))
    }) || edges.edge(nodes, Side::End).is_some_and(|n| {
        matches!(
            kind(n),
            NodeKind::SoftBreak | NodeKind::HardBreak | NodeKind::NonBreakingSpace
        ) || bare_text(n).is_some_and(|v| {
            if bare_suffix(n) {
                return nodes.last().is_some_and(|last| id(last) == id(n))
                    && (ends_with_mark(v, mark) || (closing_space(v) && padded_mark(nodes, mark)))
                    && !closes_early(nodes, mark);
            }
            closing_space(v) || ends_with_mark(v, mark)
        })
    })
}

/// The last text ends in padding before its suffix. A mark in any text needs
/// braces, since a repair may escape one mark and leave the next to close the
/// pair. The marks beside a brace in a lone text get no escape.
fn padded_mark(nodes: Arr<'_>, mark: char) -> bool {
    let lone = nodes.len() == 1;
    nodes.iter().any(|node| {
        bare_text(node)
            .filter(|v| v.contains(mark))
            .is_some_and(|v| !lone || lone_mark_closes(v, mark))
    })
}

/// Whether a node before the last would close a braced pair: a text with the
/// literal `{*}`, or a raw spelling with `*}`, which no repair can escape.
fn closes_early(nodes: Arr<'_>, mark: char) -> bool {
    let last = nodes.len().saturating_sub(1);
    nodes.iter().take(last).any(|node| {
        bare_text(node).is_some_and(|v| {
            if kind(node) == NodeKind::Text {
                holds_braced_mark(v, mark)
            } else {
                v.split(mark)
                    .skip(1)
                    .any(|rest| rest.starts_with(super::ch::RBRACE))
            }
        })
    })
}

fn lone_mark_closes(value: &str, mark: char) -> bool {
    value.rsplit_once(mark).is_some_and(|(before, behind)| {
        !behind.starts_with(super::ch::RBRACE)
            && before.split(mark).any(|v| !v.ends_with(super::ch::LBRACE))
    })
}

fn holds_braced_mark(value: &str, mark: char) -> bool {
    value
        .split(mark)
        .zip(value.split(mark).skip(1))
        .any(|(l, r)| l.ends_with(super::ch::LBRACE) && r.starts_with(super::ch::RBRACE))
}

/// C2-I-048: the mark closes the pair before a brace, so a suffix does not
/// shield it. Behind a literal `{` it closes nothing.
fn ends_with_mark(value: &str, mark: char) -> bool {
    value.ends_with(mark) && !value.trim_end_matches(mark).ends_with(super::ch::LBRACE)
}
