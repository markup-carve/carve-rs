//! Text openers that still occupy the inline cap before an authored span.

use super::super::node::{N, children, text};
use crate::ast::NodeKind;
use crate::view::Arr;
use crate::write::grammar::{self, byte};
use crate::write::node::kind;

#[derive(Clone, Copy)]
struct Opener<'t> {
    node: N<'t>,
    at: usize,
    bare_after_brace: Option<usize>,
}

fn in_text<'t>(node: N<'t>, open: &mut Vec<Opener<'t>>) {
    let bytes = text(node).as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        let next = bytes.get(at + 1).copied();
        if bytes.get(at) == Some(&byte::LBRACE)
            && next.is_some_and(|b| matches!(b, b'*' | b'_' | b'=' | b'/'))
        {
            open.push(Opener {
                node,
                at,
                bare_after_brace: next.filter(|b| grammar::BARE.has(*b)).map(|_| at + 1),
            });
            at += 2;
        } else {
            if bytes.get(at).is_some_and(|b| grammar::BARE.has(*b))
                && (at == 0 || bytes.get(at - 1) != Some(&b'\\'))
            {
                open.push(Opener {
                    node,
                    at,
                    bare_after_brace: None,
                });
            }
            at += 1;
        }
    }
}

/// C2-I-118: before each authored span, free the most recent text openers
/// until its own opener is below the cap. A braced mark also needs its bare
/// mark escaped when the brace is escaped.
pub(super) fn needed(group: Arr<'_>) -> Vec<(N<'_>, usize)> {
    let mut escaped = Vec::new();
    for block in group {
        if kind(block) != NodeKind::Paragraph {
            continue;
        }
        let mut open = Vec::new();
        for node in children(block) {
            if kind(node) == NodeKind::Text {
                in_text(node, &mut open);
            } else if kind(node) == NodeKind::Span {
                while open.len() >= crate::tables::INLINE_DEPTH {
                    let Some(last) = open.pop() else {
                        break;
                    };
                    escaped.push((last.node, last.at));
                    if let Some(at) = last.bare_after_brace {
                        escaped.push((last.node, at));
                    }
                }
            }
        }
    }
    escaped
}
