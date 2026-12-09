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
    let Some((text, _)) = paragraph_rest(paragraph, input) else {
        return false;
    };
    let arena = comrak::Arena::new();
    let tree = comrak::parse_document(&arena, &text, reading.options);
    deeper_than(tree, &text, reading, budget)
}

/// carve-rs#5622: builds the lists comrak left as text at its chain cap. The rest of each capped paragraph is read
/// again, and its containers take the paragraph's place, with source positions in `input`. Call it only on a tree
/// [`too_deep`] accepted, so the nesting stays within the limit.
pub(super) fn graft<'a>(
    arena: &'a comrak::Arena<'a>,
    root: &'a AstNode<'a>,
    input: &str,
    options: &comrak::Options<'_>,
) {
    if may_reach(input) {
        graft_within(arena, root, input, input, options);
    }
}

/// [`graft`] over a tree read from `text`; `document` is the whole input, whose definitions a rest reads with.
fn graft_within<'a>(
    arena: &'a comrak::Arena<'a>,
    root: &'a AstNode<'a>,
    text: &str,
    document: &str,
    options: &comrak::Options<'_>,
) {
    let mut stack = vec![(root, 1usize)];
    while let Some((node, chain)) = stack.pop() {
        let capped =
            chain > COMRAK_CHAIN && matches!(node.data.borrow().value, NodeValue::Paragraph);
        if capped && let Some((rest, shift)) = paragraph_rest(node, text) {
            let tree = read_rest(arena, &rest, document, options);
            if tree
                .first_child()
                .is_some_and(|first| levels(&first.data.borrow().value) > 0)
            {
                graft_within(arena, tree, &rest, document, options);
                for added in tree.descendants().skip(1) {
                    let mut data = added.data.borrow_mut();
                    shift.apply(&mut data.sourcepos);
                }
                for child in tree.children().collect::<Vec<_>>() {
                    node.insert_before(child);
                }
                node.detach();
            }
            continue;
        }
        stack.extend(node.children().map(|child| (child, chain + 1)));
    }
}

/// The rest read as a document of its own, with the whole input after it so its references find the document's
/// definitions; only the nodes of the rest stay. A rest whose last block would take in the input after it is read
/// alone.
fn read_rest<'a>(
    arena: &'a comrak::Arena<'a>,
    rest: &str,
    document: &str,
    options: &comrak::Options<'_>,
) -> &'a AstNode<'a> {
    let lines = rest.split('\n').count();
    let joined = format!("{rest}\n\n<!-- -->\n{document}");
    let tree = comrak::parse_document(arena, &joined, options);
    let children: Vec<_> = tree.children().collect();
    let (kept, after): (Vec<_>, Vec<_>) = children
        .into_iter()
        .partition(|child| child.data.borrow().sourcepos.start.line <= lines);
    if kept
        .iter()
        .any(|child| child.data.borrow().sourcepos.end.line > lines)
    {
        return comrak::parse_document(arena, rest, options);
    }
    for child in after {
        child.detach();
    }
    tree
}

/// Moves positions of a paragraph's rest read on its own back to the input.
struct Shift {
    line: usize,
    /// The bytes cut from the start of each line of the rest.
    cut: Vec<usize>,
}

impl Shift {
    fn apply(&self, pos: &mut comrak::nodes::Sourcepos) {
        for at in [&mut pos.start, &mut pos.end] {
            let cut = self
                .cut
                .get(at.line.saturating_sub(1))
                .copied()
                .unwrap_or(0);
            at.line += self.line;
            at.column += cut;
        }
    }
}

/// The rest of a paragraph comrak left at its chain cap: the rest of its first line, and each later line without
/// the indentation of the containers around it.
fn paragraph_rest(paragraph: &AstNode<'_>, input: &str) -> Option<(String, Shift)> {
    let pos = paragraph.data.borrow().sourcepos;
    let indent = pos.start.column.saturating_sub(1);
    let mut lines = input
        .split('\n')
        .skip(pos.start.line.saturating_sub(1))
        .take(pos.end.line.saturating_sub(pos.start.line) + 1);
    let first = lines.next()?;
    let rest = first
        .get(indent..)
        .filter(|rest| rest.len() < first.len())?;
    let mut text = rest.to_owned();
    let mut cut = vec![indent];
    for line in lines {
        let spaces = line.bytes().take_while(|&b| b == b' ').count().min(indent);
        text.push('\n');
        text.push_str(line.get(spaces..).unwrap_or_default());
        cut.push(spaces);
    }
    let line = pos.start.line.saturating_sub(1);
    Some((text, Shift { line, cut }))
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
