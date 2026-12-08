//! In GFM a quote marker that would open container 201 is escaped, so the rest of
//! its line stays text, as C2-B-190 reads it and as the 0.1 importer gave it;
//! the importer refuses a deeper tree (C2-A-171). A list counts two levels,
//! its own and its item's, as in carve-js.

use super::Edit;
use comrak::nodes::{AstNode, NodeValue};

const CAP: usize = 200;

/// Whether some line can open container 201: each level spends at least one
/// byte of the line's prefix, a tab at most four columns of list indent.
pub(super) fn may_reach(input: &str) -> bool {
    input.len() > CAP
        && input.split('\n').any(|line| {
            line.bytes()
                .take_while(|b| b" \t>-*+.)0123456789[]xX".contains(b))
                .count()
                > CAP / 4
        })
}

pub(super) fn edits<'a>(
    input: &str,
    starts: &[usize],
    root: &'a AstNode<'a>,
    edits: &mut Vec<(usize, usize, Edit)>,
) {
    let mut stack = vec![(root, 0usize)];
    while let Some((node, depth)) = stack.pop() {
        let depth = depth + levels(&node.data.borrow().value);
        if depth == CAP + 1 && matches!(node.data.borrow().value, NodeValue::BlockQuote) {
            quote_edits(input, starts, node, edits);
            continue;
        }
        if depth <= CAP {
            stack.extend(node.children().map(|child| (child, depth)));
        }
    }
}

fn levels(value: &NodeValue) -> usize {
    usize::from(matches!(
        value,
        NodeValue::BlockQuote | NodeValue::List(_) | NodeValue::Item(_) | NodeValue::TaskItem(_)
    ))
}

fn quote_edits<'a>(
    input: &str,
    starts: &[usize],
    quote: &'a AstNode<'a>,
    edits: &mut Vec<(usize, usize, Edit)>,
) {
    let mut chain: Vec<_> = quote.ancestors().collect();
    chain.reverse();
    let pos = quote.data.borrow().sourcepos;
    for line in pos.start.line..=pos.end.line {
        let Some(&start) = starts.get(line - 1) else {
            continue;
        };
        let Some(at) = marker(input.as_bytes(), start, line, &chain) else {
            continue;
        };
        edits.push((at, at, Edit::Insert("\\")));
        deeper_markers(input.as_bytes(), at + 1, line, quote, edits);
    }
}

/// The offset of the last container's marker on `line`, or `None` for a lazy
/// line or a prefix this walk does not read.
fn marker<'a>(bytes: &[u8], start: usize, line: usize, chain: &[&'a AstNode<'a>]) -> Option<usize> {
    let (last, outer) = chain.split_last()?;
    let mut at = start;
    for node in outer {
        let data = node.data.borrow();
        match &data.value {
            NodeValue::Document | NodeValue::List(_) => {}
            NodeValue::BlockQuote => {
                at = quote_marker(bytes, at)? + 1;
                if matches!(bytes.get(at), Some(b' ')) {
                    at += 1;
                }
            }
            NodeValue::Item(_) | NodeValue::TaskItem(_) => {
                let width = item_width(node)?;
                if line != data.sourcepos.start.line
                    && !bytes.get(at..at + width)?.iter().all(|&b| b == b' ')
                {
                    return None;
                }
                at += width;
            }
            _ => return None,
        }
    }
    matches!(last.data.borrow().value, NodeValue::BlockQuote).then_some(())?;
    quote_marker(bytes, at)
}

/// The marker width of an item. A task item keeps none of its own, so it is
/// read from its list, which holds that of its first item.
fn item_width<'a>(item: &'a AstNode<'a>) -> Option<usize> {
    let list = match &item.data.borrow().value {
        NodeValue::Item(list) => return Some(list.marker_offset + list.padding),
        _ => item.parent()?,
    };
    match &list.data.borrow().value {
        NodeValue::List(list) => Some(list.marker_offset + list.padding),
        _ => None,
    }
}

/// A `>` behind at most three spaces.
fn quote_marker(bytes: &[u8], at: usize) -> Option<usize> {
    let spaces = bytes
        .get(at..)?
        .iter()
        .take(3)
        .take_while(|&&b| b == b' ')
        .count();
    (bytes.get(at + spaces) == Some(&b'>')).then_some(at + spaces)
}

/// The markers of the quotes inside the escaped one are text now; one glued
/// to the mark before it gets a space, as carve-js writes them.
fn deeper_markers<'a>(
    bytes: &[u8],
    mut at: usize,
    line: usize,
    quote: &'a AstNode<'a>,
    edits: &mut Vec<(usize, usize, Edit)>,
) {
    let mut node = quote;
    while let Some(inner) = node.children().find(|child| {
        let data = child.data.borrow();
        matches!(data.value, NodeValue::BlockQuote)
            && (data.sourcepos.start.line..=data.sourcepos.end.line).contains(&line)
    }) {
        if matches!(bytes.get(at), Some(b' ')) {
            at += 1;
        }
        let Some(next) = quote_marker(bytes, at) else {
            return;
        };
        if bytes.get(next.wrapping_sub(1)) == Some(&b'>') {
            edits.push((next, next, Edit::Insert(" ")));
        }
        at = next + 1;
        node = inner;
    }
}
