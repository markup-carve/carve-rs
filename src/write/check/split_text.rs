//! C2-W-117, C2-W-124: a text over a blank line ends its block in the source. The text loses its value then, and the
//! block around it is no loss. The parse holds what stands behind the text in the paragraphs that follow.

use super::super::hidden_losses::is_marked;
use super::super::inline::is_line_comment;
use super::super::node::{
    N, children, has, id, is_break, is_inline_parent, list, name_field, s, text, written_inlines,
};
use super::super::state::Writer;
use super::super::written_letters::OwnLetters;
use super::Check;
use super::compare::is_leaf_block;
use super::match_chars::Cursor;
use crate::ast::NodeKind;
use crate::view::{Arr, V};
use crate::write::grammar;
use crate::write::node::kind;
use std::collections::{HashMap, HashSet};
use std::hash::Hash;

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

/// Whether the text `t` behind a line break makes a blank line with it, which ends the block.
pub(super) fn ends_block_behind(before: Option<N<'_>>, t: N<'_>) -> bool {
    let first = text(t).split_once('\n');
    is_break(before) && first.is_some_and(|(line, _)| is_blank_line(line))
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
                NodeKind::HardBreak => ['*', '\n'].into_iter().for_each(|c| self.add(c)),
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

/// The type of a node and the fields that tell it from another one of the type.
type Key<'k> = (NodeKind, [Option<&'k str>; 5]);

/// A copied source reads back by its own name.
fn key_of(node: V<'_>) -> Key<'_> {
    let kind = kind(node);
    let field = |field| s(node, field);
    let fields = match kind {
        NodeKind::Emphasis | NodeKind::Strong | NodeKind::SoftBreak | NodeKind::HardBreak => {
            [None; 5]
        }
        NodeKind::Link => [None, None, field("href"), None, None],
        NodeKind::InlineExtension => {
            let source = node.get("source").and_then(|source| s(source, "name"));
            [source.or_else(|| field("name")), None, None, None, None]
        }
        _ => ["name", "target", "href", "src", "value"].map(field),
    };
    (kind, fields)
}

/// Whether the source stands in the parse as the writer copied it, so that its nodes are none of the tree.
fn is_copied(node: V<'_>) -> bool {
    match kind(node) {
        NodeKind::InlineExtension => has(node, "source"),
        NodeKind::CitationGroup => true,
        _ => false,
    }
}

/// What the writer copies for the content of `node`.
fn copied_text(node: V<'_>) -> Option<&str> {
    let body = node.get("source").and_then(|source| s(source, "body"));
    body.or_else(|| s(node, "raw"))
}

/// The nodes that the writer gives for the extension `node` where it is lost.
fn written_fallback<'k>(w: &Writer<'_>, node: V<'k>) -> Option<Arr<'k>> {
    let is_written = w.is_lost(node) || w.sources.gives_fallback(node);
    list(node, "fallback").filter(|_| is_written)
}

/// The nodes of a parsed content from its end on, and what is left of the text that the last one was.
struct Rest<'k, I> {
    nodes: I,
    text: &'k str,
}

impl<'k, I: Iterator<Item = V<'k>>> Rest<'k, I> {
    /// Whether the content ends in `node`, which it drops.
    fn ends_in(&mut self, node: V<'_>) -> bool {
        if kind(node) != NodeKind::Text {
            return self.text.is_empty()
                && self.nodes.next().is_some_and(|read| is_alike(node, read));
        }
        let value = text(node);
        if self.text.is_empty()
            && !value.is_empty()
            && let Some(read) = self
                .nodes
                .next()
                .filter(|read| kind(*read) == NodeKind::Text)
        {
            self.text = text(read);
        }
        let left = self.text.strip_suffix(value);
        left.map(|left| self.text = left).is_some()
    }
}

/// Whether the parse holds `node` as `read`, with all nodes below it.
fn is_alike(node: V<'_>, read: V<'_>) -> bool {
    if key_of(node) != key_of(read) {
        return false;
    }
    if is_copied(node) || !is_inline_parent(node) {
        return true;
    }
    let mut rest = Rest {
        nodes: children(read).iter().rev(),
        text: "",
    };
    children(node).iter().rev().all(|node| rest.ends_in(node))
        && rest.text.is_empty()
        && rest.nodes.next().is_none()
}

/// Whether the parsed paragraph `read` ends in `nodes` and holds only the end of a text in front of them.
fn ends_in_all(read: V<'_>, nodes: Arr<'_>) -> bool {
    let mut rest = Rest {
        nodes: children(read).iter().rev(),
        text: "",
    };
    if !nodes.iter().rev().all(|node| rest.ends_in(node)) {
        return false;
    }
    let is_text = |node: V<'_>| kind(node) == NodeKind::Text;
    let is_text_left = !rest.text.is_empty() || rest.nodes.next().is_none_or(is_text);
    is_text_left && rest.nodes.next().is_none()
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
    /// How many letters of the source stand in front of it.
    count: usize,
    /// The index of the node around it.
    above: Option<usize>,
}

impl<'k> Seen<'k> {
    /// The node with its place: the letters in front of it, or only the last ones where these are not `exact`.
    fn placed(&self, exact: bool) -> (Key<'k>, (usize, Before)) {
        let place = if exact {
            (self.count, Before::default())
        } else {
            (0, self.before)
        };
        (key_of(self.node), place)
    }
}

/// The nodes of a content, in document order, and the letters up to its end.
#[derive(Default)]
struct Walk<'k> {
    before: Before,
    count: usize,
    seen: Vec<Seen<'k>>,
}

impl<'k> Walk<'k> {
    fn add(&mut self, w: &Writer<'_>, node: V<'k>, above: Option<usize>) {
        let own = OwnLetters::of(node);
        if kind(node) == NodeKind::Text {
            self.count += own.before;
            return add_letters(&mut self.before, Some(text(node)));
        }
        let index = self.seen.len();
        self.seen.push(Seen {
            node,
            before: self.before,
            count: self.count,
            above,
        });
        if let Some(fallback) = written_fallback(w, node) {
            for node in fallback {
                self.add(w, node, Some(index));
            }
            return;
        }
        self.count += own.before;
        let (_, [name, ..]) = key_of(node);
        add_letters(&mut self.before, name);
        let copied = copied_text(node);
        add_letters(&mut self.before, copied.or_else(|| s(node, "target")));
        add_letters(&mut self.before, s(node, "value"));
        if copied.is_none() {
            for child in written_inlines(node) {
                self.add(w, child, Some(index));
            }
        }
        for field in ["href", "src"] {
            add_letters(&mut self.before, s(node, field));
        }
        self.count += own.behind;
    }
}

/// What the texts of a block can spell.
struct Spelled<'k> {
    words: HashSet<&'k str>,
    marks: HashSet<char>,
}

impl<'k> Spelled<'k> {
    fn in_text(text: &'k str) -> Self {
        Self {
            words: words(text).collect(),
            marks: text.chars().filter(char::is_ascii_punctuation).collect(),
        }
    }

    /// The key of `node` if no text can hold one like it.
    fn key_of<'n>(&self, node: V<'n>) -> Option<Key<'n>> {
        (!self.can_hold(node)).then(|| key_of(node))
    }

    /// Whether the texts hold a part that each spelling of a node like `node` has.
    fn can_hold(&self, node: V<'_>) -> bool {
        let (kind, fields) = key_of(node);
        let mut fields = fields.into_iter().flatten().peekable();
        if fields.peek().is_none() {
            let mark = grammar::delimiter(kind).map(char::from);
            return self.marks.contains(&mark.unwrap_or('['));
        }
        fields.all(|field| {
            words(field)
                .next()
                .is_none_or(|word| self.words.contains(word))
        })
    }
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    let words = text.split(|c: char| !c.is_alphanumeric());
    words.filter(|word| !word.is_empty())
}

/// Adds what a text can spell of `node` to `joined`, with a blank where a node parts two texts. A lost comment can write
/// its value as text, and the parse reads the nodes in a copied source.
fn join_text(w: &Writer<'_>, node: N<'_>, joined: &mut String) {
    if kind(node) == NodeKind::Text {
        return joined.push_str(text(node));
    }
    if writes_nothing(node) {
        return;
    }
    joined.push(' ');
    let nodes = written_fallback(w, node).map(|nodes| nodes.iter().collect());
    if kind(node) == NodeKind::Comment {
        joined.push_str(text(node));
    } else if let Some(copied) = copied_text(node).filter(|_| nodes.is_none()) {
        joined.push_str(copied);
    } else {
        for node in nodes.unwrap_or_else(|| written_inlines(node)) {
            join_text(w, node, joined);
        }
    }
    joined.push(' ');
}

/// Whether each node of `tree` stands in `read` too. The `lost` nodes hold none. Equal nodes behind equally many letters
/// are one, but where the parse gives other letters than the tree, only the last letters in front of them count. Then a
/// node that no text can hold, as `spelled` tells, may also stand elsewhere.
fn held_in(
    tree: &[Seen<'_>],
    read: &[Seen<'_>],
    lost: &[bool],
    spelled: Option<&Spelled<'_>>,
) -> Vec<bool> {
    let mut held = vec![false; tree.len()];
    hold(
        &keys(tree, |seen| Some(seen.placed(spelled.is_none()))),
        &keys(read, |seen| Some(seen.placed(spelled.is_none()))),
        lost,
        &mut held,
    );
    if let Some(spelled) = spelled {
        hold(
            &keys(tree, |seen| spelled.key_of(seen.node)),
            &keys(read, |seen| spelled.key_of(seen.node)),
            lost,
            &mut held,
        );
    }
    held
}

fn keys<'k, K>(seen: &[Seen<'k>], key_of: impl Fn(&Seen<'k>) -> Option<K>) -> Vec<Option<K>> {
    seen.iter().map(key_of).collect()
}

/// Marks each node of the tree as held whose key the parse has as often. Of more nodes than the parse has, nothing tells
/// which one is lost, so none is held. A node without a key stays as it is.
fn hold<K: Hash + Eq>(tree: &[Option<K>], read: &[Option<K>], lost: &[bool], held: &mut [bool]) {
    let there = counts(read.iter().flatten());
    let standing = tree.iter().zip(lost).filter(|(_, is_lost)| !**is_lost);
    let wanted = counts(standing.filter_map(|(key, _)| key.as_ref()));
    for ((key, is_lost), held) in tree.iter().zip(lost).zip(held) {
        let is_there = |key: &K| there.get(key) >= wanted.get(key);
        *held = *held || (!is_lost && key.as_ref().is_some_and(is_there));
    }
}

fn counts<K: Hash + Eq>(keys: impl Iterator<Item = K>) -> HashMap<K, usize> {
    let mut counts = HashMap::new();
    keys.for_each(|key| *counts.entry(key).or_default() += 1);
    counts
}

/// Whether each node of `tree` or one above it was reported lost.
fn lost_in(w: &Writer<'_>, tree: &[Seen<'_>]) -> Vec<bool> {
    let mut lost: Vec<bool> = Vec::with_capacity(tree.len());
    for Seen { node, above, .. } in tree {
        let is_below = above.is_some_and(|above| lost.get(above) == Some(&true));
        lost.push(is_below || w.is_lost(*node));
    }
    lost
}

/// The index of the first of `nodes` that is a text over a blank line and lost its value among `losses`.
fn first_split(losses: &[(N<'_>, Option<String>)], nodes: Arr<'_>) -> Option<usize> {
    let (split, _) = losses.iter().find(|(node, field)| {
        field.as_deref() == Some("value") && kind(*node) == NodeKind::Text && is_split(*node)
    })?;
    nodes.iter().position(|node| id(node) == id(*split))
}

/// Reports each node of the block `e` behind the first text over a blank line that lost its value, if the parse does not
/// hold it. That starts with the block for `e` in `as_`. The losses of `c` from `from` on are those of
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
    let behind = nodes.from(at + 1);
    if !behind.iter().any(|node| holds_losable(w, node)) {
        return paragraphs.further;
    }
    // Mostly the last paragraph holds all of them, and then none is lost.
    let last = as_.get(paragraphs.further);
    if last.is_some_and(|last| is_inline_parent(last) && ends_in_all(last, behind)) {
        return paragraphs.further;
    }
    let (mut tree, mut read) = (Walk::default(), Walk::default());
    for (index, node) in nodes.iter().enumerate() {
        tree.add(w, node, None);
        if index == at {
            tree.seen.clear();
        }
    }
    let mut in_front = Paragraphs::default();
    in_front.add_nodes(nodes.slice(0, at).unwrap_or_else(Arr::empty));
    for (index, block) in as_.iter().take(paragraphs.further + 1).enumerate() {
        // A text can open a block that is none in the end.
        for node in children(block) {
            read.add(w, node, None);
        }
        if index == in_front.further {
            read.seen.clear();
        }
    }
    let mut joined = String::new();
    let spelled = (tree.count != read.count).then(|| {
        for node in nodes {
            join_text(w, node, &mut joined);
        }
        Spelled::in_text(&joined)
    });
    lose_unheld(w, c, (&tree.seen, &read.seen), spelled.as_ref());
    paragraphs.further
}

/// Reports each of the nodes `tree` that `read` does not hold or that is split, but none below another loss.
fn lose_unheld<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    (tree, read): (&[Seen<'t>], &[Seen<'_>]),
    spelled: Option<&Spelled<'_>>,
) {
    let held = held_in(tree, read, &lost_in(w, tree), spelled);
    let names = longer_names(read, spelled.is_none());
    let mut is_below_loss: Vec<bool> = Vec::with_capacity(tree.len());
    for (seen, is_held) in tree.iter().zip(held) {
        let Seen { node, above, .. } = seen;
        let is_below = above.is_some_and(|above| is_below_loss.get(above) == Some(&true));
        let is_lost = !is_below && may_be_lost(w, *node) && (!is_held || is_split(*node));
        if is_lost {
            let is_comment = kind(*node) == NodeKind::Comment;
            let place = seen.placed(spelled.is_none()).1;
            let longer = names.get(&(kind(*node), place)).copied();
            let field = if is_comment {
                Some("value")
            } else {
                name_field(*node).filter(|field| is_lengthened(s(*node, field), longer))
            };
            let field = field.map(str::to_string);
            c.losses.push((*node, field));
        }
        is_below_loss.push(is_below || is_lost || w.is_lost(*node));
    }
}

/// The mentions and tags of a parse by their places.
fn longer_names<'k>(
    read: &[Seen<'k>],
    exact: bool,
) -> HashMap<(NodeKind, (usize, Before)), &'k str> {
    let names = read.iter().filter_map(|seen| {
        let name = s(seen.node, name_field(seen.node)?)?;
        Some(((kind(seen.node), seen.placed(exact).1), name))
    });
    names.collect()
}

/// Whether the text behind a node has made its `name` the `longer` one.
fn is_lengthened(name: Option<&str>, longer: Option<&str>) -> bool {
    let rest = name.and_then(|name| longer?.strip_prefix(name));
    rest.is_some_and(|rest| !rest.is_empty())
}

fn is_split(node: N<'_>) -> bool {
    blank_lines_in(node) > 0
}

fn may_be_lost(w: &Writer<'_>, node: N<'_>) -> bool {
    reads_back_alone(node) && !w.is_lost(node)
}

/// Whether `node` or one that the writer spells below it may be lost.
fn holds_losable(w: &Writer<'_>, node: N<'_>) -> bool {
    let holds_nodes = || is_inline_parent(node) && !is_copied(node);
    may_be_lost(w, node)
        || holds_nodes() && children(node).iter().any(|node| holds_losable(w, node))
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
    let has_spelling = matches!(
        kind(node),
        NodeKind::Link | NodeKind::Span | NodeKind::InlineExtension | NodeKind::InlineFootnote
    );
    !has_spelling && is_inline_parent(node) && children(node).is_empty()
}
