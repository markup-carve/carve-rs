//! C2-I-089: link and span text that starts with a caret and stands behind a text `^[`.

use super::inline::is_inline_node;
use super::node::{N, children, for_each_slot, text};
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

pub(super) fn leading_caret_text(pair: N<'_>) -> Option<N<'_>> {
    children(pair)
        .first()
        .filter(|n| kind(*n) == NodeKind::Text && text(*n).starts_with(ch::CARET))
}
