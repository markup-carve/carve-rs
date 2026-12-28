//! C2-W-117, C2-W-124: a text over a blank line ends its block in the source. The text loses its value then, and the
//! block around it is no loss. The parse holds what stands behind the text in the paragraphs that follow.

use super::super::hidden_losses::is_marked;
use super::super::inline::is_line_comment;
use super::super::node::{N, children, has, id, is_break, is_inline_parent, s, text, ty};
use super::super::state::Writer;
use super::Check;
use super::compare::is_leaf_block;
use super::match_chars::Cursor;
use crate::ast::NodeKind;
use crate::chars::is_blank_line;
use crate::view::{Arr, V};
use crate::write::node::kind;
use std::collections::HashMap;

/// Whether the text `t` of the leaf block `owner` goes on with a blank line where the parse ended.
pub(super) fn blank_line_left(t: N<'_>, es: &[N<'_>], at: &Cursor, owner: N<'_>) -> bool {
    let before = at.i.checked_sub(1).and_then(|before| es.get(before));
    let is_line_start = at.vi == 0 && (at.i == 0 || is_break(before.copied()));
    let mut lines = text(t).get(at.vi..).unwrap_or_default().split('\n');
    let is_at_line_end = lines.next().is_some_and(is_blank_line);
    is_at_line_end
        && lines.next().is_some_and(is_blank_line)
        && !is_line_start
        && is_leaf_block(owner)
}

/// Whether `e` was reported lost, or its inlines hold a lost soft break whose blank line split it (C2-W-124).
/// No spelling repairs either, and the loss is already reported at the node.
pub(super) fn lost_or_split(w: &Writer<'_>, e: V<'_>) -> bool {
    w.is_lost(e) || holds_lost_break(w, e)
}

/// `lost_or_split`, but not for a code span: one that lost its value (C2-W-016) or its place in a joined run (C2-W-112)
/// still stands in the source, where the text behind it can turn it into a raw inline.
pub(super) fn is_unrepairable(w: &Writer<'_>, node: V<'_>) -> bool {
    kind(node) != NodeKind::Code && lost_or_split(w, node)
}

fn holds_lost_break(w: &Writer<'_>, e: V<'_>) -> bool {
    is_inline_parent(e)
        && children(e)
            .iter()
            .any(|n| (kind(n) == NodeKind::SoftBreak && w.is_lost(n)) || holds_lost_break(w, n))
}

/// How many times blank lines part `value`.
fn blank_lines(value: &str) -> usize {
    let mut lines = value.split('\n').skip(1).peekable();
    let (mut count, mut was_blank) = (0, false);
    while let Some(line) = lines.next()
        && lines.peek().is_some()
    {
        let is_blank = is_blank_line(line);
        count += usize::from(is_blank && !was_blank);
        was_blank = is_blank;
    }
    count
}

/// [`blank_lines`] of the texts that the source holds for `node`.
fn blank_lines_in(node: N<'_>) -> usize {
    if kind(node) == NodeKind::Text {
        return blank_lines(text(node));
    }
    if !is_inline_parent(node) || has(node, "source") {
        return 0;
    }
    children(node).iter().map(blank_lines_in).sum()
}

/// Reports each node of the block `e` that a text over a blank line splits, and each one behind the first such text that
/// the paragraphs `behind` do not hold. The losses of `c` from `from` on are those of `e`. Returns how many paragraphs
/// `e` reads back as behind the first one.
pub(super) fn lose_behind<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    e: N<'t>,
    behind: Arr<'_>,
    from: usize,
) -> usize {
    let losses = c.losses.get(from..).unwrap_or_default();
    let split = losses.iter().find(|(node, field)| {
        field.as_deref() == Some("value")
            && kind(*node) == NodeKind::Text
            && blank_lines_in(*node) > 0
    });
    let Some(&(split, _)) = split else {
        return 0;
    };
    let nodes = children(e);
    let Some(at) = nodes.iter().position(|node| id(node) == id(split)) else {
        return 0;
    };
    let count = nodes.iter().map(blank_lines_in).sum();
    let paragraphs = behind.iter().take(count);
    let read = paragraphs.filter(|block| is_inline_parent(*block));
    let mut held: HashMap<String, usize> = HashMap::new();
    for node in read.flat_map(children) {
        *held.entry(key_of(w, node)).or_default() += 1;
    }
    let mut is_held = |node: N<'_>| {
        let left = held.get_mut(&key_of(w, node)).filter(|left| **left > 0);
        left.map(|left| *left -= 1).is_some()
    };
    let nodes = nodes.iter().enumerate();
    let lost = nodes.filter(|&(index, node)| {
        reads_back_alone(node)
            && !w.is_lost(node)
            && (blank_lines_in(node) > 0 || (index > at && !is_held(node)))
    });
    c.losses.extend(lost.map(|(_, node)| {
        let is_comment = kind(node) == NodeKind::Comment;
        (node, is_comment.then(|| "value".to_string()))
    }));
    count
}

/// Whether `node` has marks of its own and reads back as itself or not at all. The writer joins verbatim spans and copies
/// sources, and their losses are named where that happens.
fn reads_back_alone(node: N<'_>) -> bool {
    let is_named_elsewhere = match kind(node) {
        NodeKind::SoftBreak
        | NodeKind::HardBreak
        | NodeKind::NonBreakingSpace
        | NodeKind::SmartPunctuation
        | NodeKind::Code
        | NodeKind::Math
        | NodeKind::RawInline
        | NodeKind::LiteralInline
        | NodeKind::CitationGroup
        | NodeKind::Abbreviation
        | NodeKind::FootnoteRef => true,
        NodeKind::InlineExtension => {
            has(node, "source") || s(node, "name").is_some_and(|name| name.contains('.'))
        }
        NodeKind::Link | NodeKind::Image => has(node, "key"),
        _ => false,
    };
    let is_split = blank_lines_in(node) > 0;
    let is_comment = kind(node) == NodeKind::Comment && !is_line_comment(node);
    !is_named_elsewhere && (is_comment || is_marked(node)) && (is_split || !writes_nothing(node))
}

fn writes_nothing(node: N<'_>) -> bool {
    is_inline_parent(node) && children(node).is_empty()
}

/// The type of `node` and what tells it from another one of the type, but for its content. An extension that holds
/// another one at its start can be gone, and then the inner one stands alone.
fn key_of(w: &Writer<'_>, node: V<'_>) -> String {
    let fields = ["name", "target", "href", "src", "value"];
    let fields = fields.into_iter().filter_map(|field| s(node, field));
    let key = fields.fold(ty(node).to_string(), |key, value| format!("{key} {value}"));
    let is_extension = |node: V<'_>| kind(node) == NodeKind::InlineExtension && !w.is_lost(node);
    if is_extension(node) && children(node).first().is_some_and(is_extension) {
        return key + " [";
    }
    key
}
