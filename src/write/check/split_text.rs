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
use crate::view::{Arr, V};
use crate::write::node::kind;
use std::collections::HashMap;

fn is_blank_line(line: &str) -> bool {
    crate::chars::is_blank_line(line.strip_suffix('\r').unwrap_or(line))
}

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

/// Counts the paragraphs that blank lines part, over the texts of a block and what stands between them.
#[derive(Default)]
struct Paragraphs {
    further: usize,
    /// Whether the line holds something so far, and whether a line before it did.
    line_has_content: bool,
    has_content: bool,
    is_behind_blank_line: bool,
}

impl Paragraphs {
    fn add_nodes(&mut self, nodes: Arr<'_>) {
        for node in nodes {
            match kind(node) {
                NodeKind::Text => text(node).chars().for_each(|c| self.add(c)),
                NodeKind::SoftBreak => self.add('\n'),
                _ if writes_nothing(node) => {}
                _ => {
                    self.add('*');
                    if is_inline_parent(node) && !has(node, "source") {
                        self.add_nodes(children(node));
                        self.add('*');
                    }
                }
            }
        }
    }

    fn add(&mut self, c: char) {
        match c {
            '\n' => {
                self.is_behind_blank_line |= self.has_content && !self.line_has_content;
                self.line_has_content = false;
            }
            ' ' | '\t' | '\r' => {}
            _ => {
                self.further += usize::from(self.is_behind_blank_line);
                self.is_behind_blank_line = false;
                self.line_has_content = true;
                self.has_content = true;
            }
        }
    }
}

/// The type of a node and the fields that tell it from another one of the type. A copied source reads back by its own
/// name.
type Key<'k> = (&'k str, [Option<&'k str>; 5]);

fn key_of(node: V<'_>) -> Key<'_> {
    let fields = ["name", "target", "href", "src", "value"];
    let source = node.get("source").and_then(|source| s(source, "name"));
    let field = |field| {
        source
            .filter(|_| field == "name")
            .or_else(|| s(node, field))
    };
    (ty(node), fields.map(field))
}

/// The last letters and digits in front of a node. They are the same where a node in front reads back as text.
type Before = [char; 8];

fn add_letters(before: &mut Before, value: Option<&str>) {
    let letters = value.unwrap_or_default().chars().rev();
    let last: Vec<_> = letters
        .filter(|c| c.is_alphanumeric())
        .take(before.len())
        .collect();
    before.rotate_left(last.len());
    for (place, letter) in before.iter_mut().rev().zip(last) {
        *place = letter;
    }
}

struct Seen<'k> {
    node: V<'k>,
    before: Before,
    /// The index of the node around it.
    above: Option<usize>,
}

/// The nodes of a content, in document order, and the letters up to its end.
#[derive(Default)]
struct Walk<'k> {
    before: Before,
    seen: Vec<Seen<'k>>,
}

impl<'k> Walk<'k> {
    fn add(&mut self, node: V<'k>, above: Option<usize>) {
        if kind(node) == NodeKind::Text {
            return add_letters(&mut self.before, Some(text(node)));
        }
        let index = self.seen.len();
        self.seen.push(Seen {
            node,
            before: self.before,
            above,
        });
        let (_, [name, ..]) = key_of(node);
        add_letters(&mut self.before, name);
        let copied = node.get("source").and_then(|source| s(source, "body"));
        let copied = copied.or_else(|| s(node, "raw"));
        if copied.is_some() || !is_inline_parent(node) {
            add_letters(&mut self.before, copied.or_else(|| s(node, "target")));
            add_letters(&mut self.before, s(node, "value"));
        } else {
            for child in children(node) {
                self.add(child, Some(index));
            }
        }
        for field in ["href", "src"] {
            add_letters(&mut self.before, s(node, field));
        }
    }
}

/// Whether each node of `tree` stands in `read` too. Of equal nodes, the ones behind the same letters go together.
fn held_in(tree: &[Seen<'_>], read: &[Seen<'_>]) -> Vec<bool> {
    let mut placed: HashMap<(Key<'_>, Before), usize> = HashMap::new();
    let mut left: HashMap<Key<'_>, usize> = HashMap::new();
    for seen in read {
        let key = key_of(seen.node);
        *placed.entry((key, seen.before)).or_default() += 1;
        *left.entry(key).or_default() += 1;
    }
    let mut held: Vec<bool> = Vec::with_capacity(tree.len());
    for seen in tree {
        let key = key_of(seen.node);
        let is_placed = take(placed.get_mut(&(key, seen.before)));
        held.push(is_placed && take(left.get_mut(&key)));
    }
    for (seen, held) in tree.iter().zip(&mut held) {
        *held = *held || take(left.get_mut(&key_of(seen.node)));
    }
    held
}

fn take(left: Option<&mut usize>) -> bool {
    let left = left.filter(|left| **left > 0);
    left.map(|left| *left -= 1).is_some()
}

/// The index of the first of `nodes` that is a text over a blank line and lost its value among `losses`.
fn first_split(losses: &[(N<'_>, Option<String>)], nodes: Arr<'_>) -> Option<usize> {
    let (split, _) = losses.iter().find(|(node, field)| {
        field.as_deref() == Some("value") && kind(*node) == NodeKind::Text && is_split(*node)
    })?;
    nodes.iter().position(|node| id(node) == id(*split))
}

/// Reports each node of the block `e` that a text over a blank line splits, and each one behind the first such text that
/// the parse does not hold. That starts with the block for `e` in `as_`. The losses of `c` from `from` on are those of
/// `e`. Returns how many paragraphs `e` reads back as behind the first one.
pub(super) fn lose_behind<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    e: N<'t>,
    as_: Arr<'_>,
    from: usize,
) -> usize {
    let nodes = children(e);
    let Some(at) = first_split(c.losses.get(from..).unwrap_or_default(), nodes) else {
        return 0;
    };
    let mut paragraphs = Paragraphs::default();
    paragraphs.add_nodes(nodes);
    let split = nodes.iter().take(at);
    let split = split.filter(|node| is_split(*node) && may_be_lost(w, *node));
    c.losses.extend(split.map(|node| (node, None)));
    let (mut tree, mut read) = (Walk::default(), Walk::default());
    for (index, node) in nodes.iter().enumerate() {
        tree.add(node, None);
        if index == at {
            tree.seen.clear();
        }
    }
    let mut in_front = Paragraphs::default();
    in_front.add_nodes(nodes.slice(0, at).unwrap_or_else(Arr::empty));
    for (index, block) in as_.iter().take(paragraphs.further + 1).enumerate() {
        if is_inline_parent(block) {
            children(block).iter().for_each(|node| read.add(node, None));
        }
        if index == in_front.further {
            read.seen.clear();
        }
    }
    lose_unheld(w, c, &tree.seen, &read.seen);
    paragraphs.further
}

/// Reports each of the nodes `tree` that `read` does not hold or that is split, but none below another loss.
fn lose_unheld<'t>(w: &Writer<'t>, c: &mut Check<'t>, tree: &[Seen<'t>], read: &[Seen<'_>]) {
    let mut is_below_loss: Vec<bool> = Vec::with_capacity(tree.len());
    for (Seen { node, above, .. }, is_held) in tree.iter().zip(held_in(tree, read)) {
        let is_below = above.is_some_and(|above| is_below_loss.get(above) == Some(&true));
        let is_lost = !is_below && may_be_lost(w, *node) && (!is_held || is_split(*node));
        if is_lost {
            let is_comment = kind(*node) == NodeKind::Comment;
            let field = is_comment.then(|| "value".to_string());
            c.losses.push((*node, field));
        }
        is_below_loss.push(is_below || is_lost || w.is_lost(*node));
    }
}

fn is_split(node: N<'_>) -> bool {
    blank_lines_in(node) > 0
}

fn may_be_lost(w: &Writer<'_>, node: N<'_>) -> bool {
    reads_back_alone(node) && !w.is_lost(node)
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
    let is_comment = kind(node) == NodeKind::Comment && !is_line_comment(node);
    !is_named_elsewhere
        && (is_comment || is_marked(node))
        && (is_split(node) || !writes_nothing(node))
}

fn writes_nothing(node: N<'_>) -> bool {
    is_inline_parent(node) && children(node).is_empty()
}
