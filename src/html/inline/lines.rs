//! Comment-only lines (C2-H-069).
use super::{Node, addr};
use crate::hash::AddrSet;

/// One inline node of a leaf in source order, for the line test of C2-H-069.
enum Item<'n, 'a> {
    Break(&'n Node<'a>),
    /// A comment, or text of spaces and tabs.
    Quiet(&'n Node<'a>, bool),
    /// Other content, or the edge of a node with children.
    Loud,
}

fn flatten<'n, 'a>(nodes: &'n [Node<'a>]) -> Vec<Item<'n, 'a>> {
    let mut out = Vec::new();
    let mut parents = Vec::new();
    let mut rest = nodes;
    loop {
        while let Some((n, tail)) = rest.split_first() {
            rest = tail;
            match n {
                Node::SoftBreak(_) | Node::HardBreak(_) => out.push(Item::Break(n)),
                Node::Comment(_) => out.push(Item::Quiet(n, true)),
                Node::Text(t) if t.value.trim_matches([' ', '\t']).is_empty() => {
                    out.push(Item::Quiet(n, false));
                }
                _ => {
                    out.push(Item::Loud);
                    if let Some(children) = n.children() {
                        parents.push(tail);
                        rest = children;
                    }
                }
            }
        }
        let Some(tail) = parents.pop() else {
            return out;
        };
        out.push(Item::Loud);
        rest = tail;
    }
}

fn has_comment(nodes: &[Node]) -> bool {
    let mut pending = Vec::new();
    let mut rest = nodes;
    loop {
        while let Some((n, tail)) = rest.split_first() {
            if matches!(n, Node::Comment(_)) {
                return true;
            }
            rest = tail;
            if let Some(children) = n.children()
                && !matches!(children, [] | [Node::Text(_)])
            {
                if !rest.is_empty() {
                    pending.push(rest);
                }
                rest = children;
            }
        }
        let Some(tail) = pending.pop() else {
            return false;
        };
        rest = tail;
    }
}

/// Marks the comments of each comment-only line of a leaf, at any nesting
/// depth, with the break behind the line, or before it at the end (C2-H-069).
pub(in crate::html) fn hide_comment_lines(nodes: &[Node], hidden: &mut AddrSet<usize>) {
    if matches!(nodes, [] | [Node::Text(_)]) || !has_comment(nodes) {
        return;
    }
    let items = flatten(nodes);
    if !items.iter().any(|item| matches!(item, Item::Break(_))) {
        return;
    }
    let mut prev_break: Option<&Node> = None;
    let mut line: Vec<(&Node, bool)> = Vec::new();
    let (mut comment, mut quiet) = (false, true);
    let mut it = items.iter().peekable();
    while let Some(item) = it.next() {
        match item {
            Item::Quiet(n, c) => {
                line.push((n, *c));
                comment |= *c;
            }
            Item::Loud => quiet = false,
            Item::Break(_) => {}
        }
        let at_end = it.peek().is_none();
        let brk = if let Item::Break(b) = item {
            Some(*b)
        } else {
            None
        };
        if brk.is_none() && !at_end {
            continue;
        }
        if comment && quiet {
            hidden.extend(line.iter().filter(|(_, c)| *c).map(|(n, _)| addr(n)));
            if let Some(b) = brk.or(prev_break) {
                hidden.insert(addr(b));
            }
        }
        prev_break = brk;
        line.clear();
        (comment, quiet) = (false, true);
    }
}

/// What a node of a paragraph that writes no text is to its line.
pub(crate) enum LinePart {
    Break,
    Comment,
    /// Leaves nothing behind.
    Gone,
    /// Written as empty text, so its line is no comment-only line.
    Empty,
}

/// Whether each break is one that a comment-only line takes with it: the one behind it, or the one before it at the end
/// (C2-H-069).
pub(crate) fn breaks_dropped(parts: impl IntoIterator<Item = LinePart>) -> bool {
    let (mut comment, mut quiet, mut kept) = (false, true, false);
    for part in parts {
        match part {
            LinePart::Comment => comment = true,
            LinePart::Gone => {}
            LinePart::Empty => quiet = false,
            // Only the last break can still go with the line behind it.
            LinePart::Break if kept => return false,
            LinePart::Break => {
                kept = !(comment && quiet);
                (comment, quiet) = (false, true);
            }
        }
    }
    !kept || comment && quiet
}
