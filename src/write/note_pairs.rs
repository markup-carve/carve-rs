//! C2-I-089: link and span text that starts with a caret and stands behind a text `^[`.

use super::inline::is_inline_node;
use super::node::{N, children, for_each_slot, has, list, s, text};
use crate::ast::NodeKind;
use crate::view::Arr;
use crate::write::grammar::{self, ch};
use crate::write::node::kind;

/// The pairs of `group` whose text starts with a caret and that stand behind a text `^[`, each with that text.
pub(super) fn pairs_behind_note(group: Arr<'_>) -> Vec<(N<'_>, N<'_>)> {
    let mut found = Vec::new();
    let mut noted = false;
    // `Err` sets `noted`: behind the content of a pair, whose own `^[` is balanced, and before an inline sequence.
    let mut pending: Vec<Result<N<'_>, bool>> = group.iter().map(Ok).collect();
    pending.reverse();
    while let Some(next) = pending.pop() {
        let node = match next {
            Ok(node) => node,
            Err(outer) => {
                noted = outer;
                continue;
            }
        };
        match kind(node) {
            NodeKind::Text => noted |= text(node).contains(grammar::INLINE_NOTE),
            // In an inline footnote the caret is written bare already.
            NodeKind::InlineFootnote => continue,
            NodeKind::Link | NodeKind::Span => {
                if noted {
                    found.extend(leading_caret_text(node).map(|first| (node, first)));
                }
                pending.push(Err(noted));
            }
            _ => {}
        }
        let start = pending.len();
        let carried = is_inline_node(kind(node));
        for_each_slot(node, false, &mut |slot, _, _| {
            // A note ends with its inline sequence.
            if !carried {
                pending.push(Err(false));
            }
            pending.extend(slot.iter().map(Ok));
        });
        if let Some(inside) = pending.get_mut(start..) {
            inside.reverse();
        }
    }
    found
}

/// The text that the link or span `pair` starts with, where that is a caret (C2-W-125 case five).
pub(super) fn leading_caret_text(pair: N<'_>) -> Option<N<'_>> {
    leading_text(children(pair))
        .flatten()
        .filter(|n| text(*n).starts_with(ch::CARET))
}

/// Whether `node` is a link or span whose text is a caret alone.
pub(super) fn is_lone_caret(node: N<'_>) -> bool {
    matches!(kind(node), NodeKind::Link | NodeKind::Span)
        && children(node)
            .single()
            .is_some_and(|n| kind(n) == NodeKind::Text && text(n) == "^")
}

/// C2-I-089: where the text `^[` stands in `before`, for the link or span `node` right behind it whose text is a caret
/// alone.
pub(super) fn lone_caret_opener(node: N<'_>, before: Option<N<'_>>) -> Option<usize> {
    let before = before.filter(|n| is_lone_caret(node) && kind(*n) == NodeKind::Text)?;
    text(before)
        .strip_suffix(grammar::INLINE_NOTE)
        .map(str::len)
}

/// Whether the extension `node` is written as its fallback, because it has no source (C2-X-023).
pub(super) fn writes_fallback(node: N<'_>) -> bool {
    !has(node, "source") && s(node, "name").is_some_and(|name| name.contains('.'))
}

/// Whether a node inside `n` is written as its content, because it has no spelling (C2-A-175, C2-X-023).
pub(super) fn holds_lost_wrapper(n: N<'_>) -> bool {
    let mut found = false;
    for_each_slot(n, false, &mut |slot, _, _| {
        found = found
            || slot.iter().any(|child| {
                matches!(kind(child), NodeKind::Ruby | NodeKind::SmallCaps)
                    || (kind(child) == NodeKind::InlineExtension && writes_fallback(child))
                    || holds_lost_wrapper(child)
            });
    });
    found
}

/// The text that `nodes` are written with first, also in a ruby, small caps or the fallback of an extension, which
/// have no mark of their own (C2-A-175, C2-X-023). `Some(None)` where something else is written first, `None` where nothing is.
fn leading_text(nodes: Arr<'_>) -> Option<Option<N<'_>>> {
    nodes.iter().find_map(|node| match kind(node) {
        NodeKind::Text => (!text(node).is_empty()).then_some(Some(node)),
        // A parenthesis stands behind the base.
        NodeKind::Ruby => Some(
            list(node, "pairs")
                .and_then(Arr::first)
                .and_then(|pair| list(pair, "base"))
                .and_then(leading_text)
                .flatten(),
        ),
        _ => unmarked_content(node).map_or(Some(None), leading_text),
    })
}

/// The content of small caps or of an extension without a source, which are written as it, with no mark of their own.
pub(super) fn unmarked_content(node: N<'_>) -> Option<Arr<'_>> {
    match kind(node) {
        NodeKind::SmallCaps => Some(children(node)),
        NodeKind::InlineExtension if writes_fallback(node) => {
            Some(list(node, "fallback").unwrap_or_else(|| children(node)))
        }
        _ => None,
    }
}
