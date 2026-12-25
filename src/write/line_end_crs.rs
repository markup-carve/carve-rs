//! C2-W-016: a CR at the end of a written line reads as part of the line ending, so no spelling keeps it.

use super::node::{children, is_break, kind, s, text, trees_equal};
use crate::ast::NodeKind;
use crate::view::{Arr, V};

const BLANKS: [char; 2] = [' ', '\t'];

enum Item<'a> {
    Text(String),
    Comment(&'a str),
    Node(V<'a>),
}

/// Whether `nodes` reads as `read` where no CR at a line end counts. The last node ends a line in a `leaf`. The own
/// fields of a node around such a CR are not compared: the group is read back as a whole after its repair.
pub(super) fn equal_without(nodes: Arr<'_>, read: Arr<'_>, leaf: bool) -> bool {
    let (nodes, read) = (items(nodes, leaf), items(read, leaf));
    nodes.len() == read.len() && nodes.iter().zip(&read).all(|(a, b)| same(a, b))
}

/// [`equal_without`] of two blocks.
pub(super) fn nodes_equal(node: V<'_>, read: V<'_>) -> bool {
    same(&Item::Node(node), &Item::Node(read))
}

fn same(a: &Item<'_>, b: &Item<'_>) -> bool {
    match (a, b) {
        (Item::Text(a), Item::Text(b)) => a == b,
        (Item::Comment(a), Item::Comment(b)) => a == b,
        (Item::Node(a), Item::Node(b)) => {
            let leaf = matches!(kind(*a), NodeKind::Paragraph | NodeKind::Heading);
            let (inside, read) = (children(*a), children(*b));
            trees_equal(*a, *b)
                || (kind(*a) == kind(*b) && !inside.is_empty() && equal_without(inside, read, leaf))
        }
        _ => false,
    }
}

/// `nodes` with adjacent texts joined (C2-A-161) and without the CR of each line they end.
fn items(nodes: Arr<'_>, leaf: bool) -> Vec<Item<'_>> {
    let mut items = Vec::with_capacity(nodes.len());
    let mut blank = false;
    for (at, node) in nodes.iter().enumerate() {
        let next = nodes.get(at + 1);
        let ends_line = next.map_or(leaf, |next| kind(next) == NodeKind::SoftBreak);
        let kept = |value| if ends_line { without_cr(value) } else { value };
        if kind(node) == NodeKind::Comment && s(node, "form") == Some("line") {
            items.push(Item::Comment(kept(s(node, "value").unwrap_or_default())));
        } else if kind(node) == NodeKind::Text {
            let value = kept(text(node));
            blank = value.is_empty() && !text(node).is_empty();
            match items.last_mut() {
                Some(Item::Text(before)) => before.push_str(value),
                _ if value.is_empty() => {}
                _ => items.push(Item::Text(value.to_owned())),
            }
        } else {
            items.push(Item::Node(node));
        }
    }
    // A last line of a lone CR is blank, so its break goes with it.
    if blank && matches!(items.last(), Some(Item::Node(node)) if is_break(Some(*node))) {
        items.pop();
    }
    items
}

/// `value` without the CR that ends it and the blanks around that CR.
fn without_cr(value: &str) -> &str {
    let line = value.trim_end_matches(BLANKS).strip_suffix('\r');
    line.map_or(value, |line| line.trim_end_matches(BLANKS))
}
