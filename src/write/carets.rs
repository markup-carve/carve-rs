//! C2-W-146, C2-W-092: a caret and a space that start a line of paragraph, term or line block text stay
//! text that `unattached-caption` reports, so the caret takes a backslash.
use super::node::{N, children, id, text};
use crate::ast::NodeKind;
use crate::view::Arr;
use crate::write::node::kind;

/// Push the text node of `node`'s own lines whose first byte is such a caret; the caller walks the slots below.
pub(super) fn caret_lines<'t>(node: N<'t>, found: &mut Vec<N<'t>>) {
    match kind(node) {
        NodeKind::Paragraph => scan_lines(children(node), true, found),
        // A term's first line starts behind its marker; its later lines read like paragraph text (C2-B-069).
        NodeKind::DefinitionTerm => scan_lines(children(node), false, found),
        NodeKind::Line => test_line_start(children(node), 0, found),
        _ => {}
    }
}

/// Whether `caret` is the first text of `caption`, which stands behind the caption's own mark and so starts no line.
pub(super) fn starts_caption<'t>(caption: N<'t>, caret: Option<&N<'t>>) -> bool {
    let first = children(caption).first().and_then(|paragraph| {
        let mut content = children(paragraph).iter();
        content.find(|n| kind(*n) != NodeKind::Text || !text(*n).is_empty())
    });
    first.is_some_and(|first| caret.is_some_and(|caret| id(*caret) == id(first)))
}

fn scan_lines<'t>(nodes: Arr<'t>, line_start: bool, found: &mut Vec<N<'t>>) {
    let mut start = line_start;
    for (at, node) in nodes.iter().enumerate() {
        match kind(node) {
            NodeKind::SoftBreak | NodeKind::HardBreak => start = true,
            NodeKind::Text => {
                if start {
                    test_line_start(nodes, at, found);
                }
                if !text(node).is_empty() {
                    start = false;
                }
            }
            // Any other node writes a mark or a body first; a break inside it starts a line of the same paragraph.
            _ => {
                scan_lines(children(node), false, found);
                start = false;
            }
        }
    }
}

fn test_line_start<'t>(nodes: Arr<'t>, at: usize, found: &mut Vec<N<'t>>) {
    let Some(node) = nodes.get(at).filter(|n| kind(*n) == NodeKind::Text) else {
        return;
    };
    let Some(rest) = text(node).strip_prefix("^ ") else {
        return;
    };
    let rest = rest.trim_start_matches([' ', '\t']);
    // A hard break writes a backslash before the newline.
    let behind = nodes
        .get(at + 1)
        .is_some_and(|n| kind(n) != NodeKind::SoftBreak);
    if !rest.is_empty() || behind {
        found.push(node);
    }
}
