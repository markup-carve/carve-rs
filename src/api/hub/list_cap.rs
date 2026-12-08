//! comrak opens no list once a container's chain passes 100 nodes, so the rest
//! of that line stays paragraph text. carve-js reads the whole nesting and
//! refuses a tree deeper than the engine limit (C2-A-171), so the rest of the
//! line is read again to measure the depth comrak did not build.

use comrak::nodes::{AstNode, NodeValue};

/// The longest container chain comrak opens a list in, the document included.
const COMRAK_CHAIN: usize = 100;
/// The nesting limit of the importer, as `JsonFacts::checked` counts it.
const LIMIT: usize = 200;

/// Whether the Markdown nesting of `input`, read as `root`, passes the limit.
pub(super) fn too_deep<'a>(
    root: &'a AstNode<'a>,
    input: &str,
    options: &comrak::Options<'_>,
    gfm: bool,
) -> bool {
    may_reach(input) && deeper_than(root, input, Reading { options, gfm }, LIMIT)
}

#[derive(Clone, Copy)]
struct Reading<'o, 'c> {
    options: &'o comrak::Options<'c>,
    /// GFM escapes the quote marker of container 201 (`quote_cap`), so that quote is text.
    gfm: bool,
}

/// Whether some line's prefix is long enough for comrak's chain: a list
/// spends at least one byte of the prefix per level, a tab at most four columns.
fn may_reach(input: &str) -> bool {
    input.len() > COMRAK_CHAIN / 4
        && input.split('\n').any(|line| {
            line.bytes()
                .take_while(|b| b" \t>-*+.)0123456789[]xX".contains(b))
                .count()
                > COMRAK_CHAIN / 4
        })
}

fn deeper_than<'a>(
    root: &'a AstNode<'a>,
    input: &str,
    reading: Reading<'_, '_>,
    budget: usize,
) -> bool {
    let mut stack = vec![(root, 0usize, 1usize)];
    while let Some((node, depth, chain)) = stack.pop() {
        let value = &node.data.borrow().value;
        let depth = depth + levels(value);
        if depth > budget {
            if reading.gfm && matches!(value, NodeValue::BlockQuote) {
                continue;
            }
            return true;
        }
        if matches!(value, NodeValue::Paragraph)
            && chain > COMRAK_CHAIN
            && rest_deeper(node, input, reading, budget - depth)
        {
            return true;
        }
        stack.extend(node.children().map(|child| (child, depth, chain + 1)));
    }
    false
}

/// Reads a paragraph comrak left at its chain cap again: the rest of its first
/// line, and each later line without the indentation of the containers around it.
fn rest_deeper<'a>(
    paragraph: &'a AstNode<'a>,
    input: &str,
    reading: Reading<'_, '_>,
    budget: usize,
) -> bool {
    let pos = paragraph.data.borrow().sourcepos;
    let indent = pos.start.column.saturating_sub(1);
    let mut lines = input
        .split('\n')
        .skip(pos.start.line.saturating_sub(1))
        .take(pos.end.line.saturating_sub(pos.start.line) + 1);
    let Some(first) = lines.next() else {
        return false;
    };
    let Some(rest) = first.get(indent..).filter(|rest| rest.len() < first.len()) else {
        return false;
    };
    let mut text = rest.to_owned();
    for line in lines {
        let spaces = line.bytes().take_while(|&b| b == b' ').count().min(indent);
        text.push('\n');
        text.push_str(line.get(spaces..).unwrap_or_default());
    }
    let arena = comrak::Arena::new();
    let tree = comrak::parse_document(&arena, &text, reading.options);
    deeper_than(tree, &text, reading, budget)
}

fn levels(value: &NodeValue) -> usize {
    usize::from(matches!(
        value,
        NodeValue::BlockQuote
            | NodeValue::List(_)
            | NodeValue::Item(_)
            | NodeValue::TaskItem(_)
            | NodeValue::Alert(_)
    ))
}
