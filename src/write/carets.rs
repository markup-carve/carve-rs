//! C2-W-146, C2-W-092: a caret and a space that start a line of paragraph, term or line block text stay
//! text that `unattached-caption` reports, so the caret takes a backslash.
use super::node::{N, children, text};
use crate::ast::NodeKind;
use crate::view::Arr;
use crate::write::grammar;
use crate::write::node::kind;

/// Push the text node of `node`'s own lines whose first byte is such a caret; the caller walks the slots below.
#[inline]
pub(super) fn caret_lines<'t>(node: N<'t>, found: &mut Vec<N<'t>>, in_caption: bool) {
    let host = kind(node);
    if grammar::caption_first(host) {
        if host == NodeKind::Line {
            test_line_start(children(node), 0, found, in_caption);
        } else {
            scan_lines(
                children(node),
                !(in_caption && grammar::SKIP_CAPTION_INITIAL),
                found,
                in_caption,
            );
        }
    } else if grammar::caption_continuation(host) {
        scan_lines(children(node), false, found, in_caption);
    }
}

fn scan_lines<'t>(nodes: Arr<'t>, line_start: bool, found: &mut Vec<N<'t>>, in_caption: bool) {
    let mut start = line_start;
    for (at, node) in nodes.iter().enumerate() {
        match kind(node) {
            NodeKind::SoftBreak | NodeKind::HardBreak => start = true,
            NodeKind::Text => {
                if start {
                    test_line_start(nodes, at, found, in_caption);
                }
                if !text(node).is_empty() {
                    start = false;
                }
            }
            // A collapsed or shortcut reference reads its key from the label spelling.
            NodeKind::Link | NodeKind::Image if grammar::content_label(node) => {
                start = false;
            }
            // Any other node writes a mark or a body first; a break inside it starts a line of the same paragraph.
            _ => {
                scan_lines(children(node), false, found, in_caption);
                start = false;
            }
        }
    }
}

fn test_line_start<'t>(nodes: Arr<'t>, at: usize, found: &mut Vec<N<'t>>, in_caption: bool) {
    let Some(node) = nodes.get(at).filter(|n| kind(*n) == NodeKind::Text) else {
        return;
    };
    let Some(rest) = text(node).strip_prefix(grammar::LINT_CAPTION_START) else {
        return;
    };
    let rest = rest.trim_start_matches([' ', '\t']);
    // Only outside captions does the hard-break backslash count for lint.
    let behind = nodes.get(at + 1).is_some_and(|n| {
        kind(n) != NodeKind::SoftBreak
            && !(in_caption
                && !grammar::CAPTION_HARD_BREAK_CONTENT
                && kind(n) == NodeKind::HardBreak)
    });
    if !rest.is_empty() || behind {
        found.push(node);
    }
}
