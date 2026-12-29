//! C2-W-117: the writer copies the source of a citation, and what it reads as is no node of the tree. This finds where the
//! copied sources stand in a written one, so that a link of the tree is told from one that they give.

use super::code_runs::is_spelled_slot;
use super::inline::is_inline_node;
use super::node::{attrs, children, classes, for_each_slot, has, id, key_values, kind, s};
use crate::ast::NodeKind;
use crate::chars::fold_label;
use crate::view::V;
use std::borrow::Cow;
use std::collections::HashSet;

/// How far behind the last piece the next one can start, but for the pieces left out between them.
const REACH: usize = 1024;
/// The same for a tooltip or an attribute: one that is not written must not be found in a later text.
const BESIDE: usize = 16;
/// How many bytes a search may read for each one of the source, so that the cost stays linear.
const EFFORT: usize = 16;

/// What a mention and a tag start with.
pub(super) const SIGILS: [char; 2] = ['@', '#'];

/// What a piece of the source belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Owner {
    Copied,
    /// The target of the link or image with this identity.
    Target(usize),
    /// What stands beside the content of a node.
    Beside,
    Other,
}

/// Something that the writer puts into the source as it is, but for backslashes.
struct Piece<'t> {
    value: Cow<'t, str>,
    owner: Owner,
    /// How many bytes around the copied source in it belong to its node.
    around: (usize, usize),
}

/// Reads the pieces of a tree in the order of the source.
#[derive(Default)]
struct Pieces<'t> {
    list: Vec<Piece<'t>>,
    /// Whether a text that can give a name counts as a copied source.
    with_texts: bool,
}

impl<'t> Pieces<'t> {
    fn add(&mut self, value: impl Into<Cow<'t, str>>, owner: Owner) {
        let value = value.into();
        if !value.trim().is_empty() {
            self.list.push(Piece {
                value,
                owner,
                around: (0, 0),
            });
        }
    }

    /// Adds the source of an inline extension, of which the body is copied and the rest gives the node.
    fn add_body(&mut self, source: V<'t>) {
        let [name, body] = ["name", "body"].map(|field| s(source, field).unwrap_or_default());
        self.list.push(Piece {
            value: format!(":{name}[{body}]").into(),
            owner: Owner::Copied,
            around: (name.len() + 2, 1),
        });
    }

    fn add_attributes(&mut self, node: V<'t>) {
        if kind(node) == NodeKind::Text {
            return;
        }
        if let Some(name) = attrs(node).and_then(|attrs| s(attrs, "id")) {
            self.add(format!("#{name}"), Owner::Beside);
        }
        for name in classes(node) {
            self.add(format!(".{name}"), Owner::Beside);
        }
        for (key, value) in key_values(node) {
            self.add(key, Owner::Beside);
            self.add(value, Owner::Beside);
        }
    }

    fn enter(&mut self, node: V<'t>) {
        let is_inline = is_inline_node(kind(node));
        if !is_inline {
            self.add_attributes(node);
        }
        match kind(node) {
            NodeKind::CitationGroup => {
                self.add(s(node, "raw").unwrap_or_default(), Owner::Copied);
            }
            NodeKind::LinkReferenceDefinition => {
                let [key, href] = ["key", "href"].map(|field| s(node, field).unwrap_or_default());
                self.add(format!("[{key}]: {href}"), Owner::Other);
            }
            NodeKind::InlineExtension => {
                if let Some(source) = node.get("source") {
                    self.add_body(source);
                }
            }
            NodeKind::Text if self.with_texts && shown_of(node).contains(SIGILS) => {
                self.add(shown_of(node), Owner::Copied);
            }
            _ => self.add(shown_of(node), Owner::Other),
        }
        for_each_slot(node, true, &mut |nodes, step, _| {
            if is_spelled_slot(node, step, false) {
                nodes.iter().for_each(|child| self.enter(child));
            }
        });
        let is_pointing = is_pointing(kind(node));
        if is_pointing {
            self.add(target_of(node), Owner::Target(id(node)));
            // The `]` in front can end an accidental link too.
            if let Some(target) = self.list.last_mut()
                && matches!(target.owner, Owner::Target(_))
            {
                target.around = (1, 0);
            }
        }
        // The definition of a reference writes its tooltip.
        if !is_pointing || s(node, "key").is_none() {
            self.add(s(node, "tooltip").unwrap_or_default(), Owner::Beside);
        }
        if is_inline {
            self.add_attributes(node);
        }
    }
}

/// What `node` writes in front of its children.
fn shown_of(node: V<'_>) -> &str {
    let field = match kind(node) {
        NodeKind::Image => "alt",
        NodeKind::Mention => "target",
        NodeKind::Tag | NodeKind::Symbol => "name",
        NodeKind::FootnoteRef | NodeKind::Abbreviation | NodeKind::Xref => "key",
        NodeKind::Autolink => {
            let href = s(node, "href").unwrap_or_default();
            let address = href.strip_prefix("mailto:");
            return address.filter(|_| has(node, "text")).unwrap_or(href);
        }
        _ => "value",
    };
    s(node, field).unwrap_or_default()
}

const fn is_pointing(kind: NodeKind) -> bool {
    matches!(kind, NodeKind::Link | NodeKind::Image)
}

/// How the target of `node` is written, or nothing for a shortcut reference.
fn target_of(node: V<'_>) -> String {
    match (s(node, "key"), s(node, "refForm")) {
        (None, _) => {
            let target = s(node, "href").or_else(|| s(node, "src"));
            format!("]({}", target.unwrap_or_default())
        }
        (Some(_), Some("shortcut")) => String::new(),
        (Some(key), Some("full")) => format!("][{key}"),
        (Some(_), Some("collapsed")) => "][]".to_string(),
        (Some(_), _) => "][".to_string(),
    }
}

/// Whether one of the sources `copied` in `doc` can give a link, an image, a reference or a definition.
fn can_copy_links(doc: V<'_>, copied: &HashSet<&str>) -> bool {
    let is_plain = |c: char| c.is_alphanumeric() || " @;,.-".contains(c);
    let label_of = |source: &&'_ str| -> Option<String> {
        let label = source.strip_prefix('[')?.strip_suffix(']')?;
        Some(fold_label(label))
    };
    let is_markup = |source: &&str| {
        let label = source.strip_prefix('[').and_then(|s| s.strip_suffix(']'));
        !label.unwrap_or(source).chars().all(is_plain)
    };
    if copied.iter().any(is_markup) {
        return true;
    }
    let labels: HashSet<String> = copied.iter().filter_map(label_of).collect();
    let is_named = |node: V<'_>| {
        kind(node) == NodeKind::LinkReferenceDefinition
            && s(node, "key").is_some_and(|key| labels.contains(&fold_label(key)))
    };
    !labels.is_empty() && children(doc).iter().any(is_named)
}

/// Finds pieces in a source, with a limit on the bytes that it reads.
struct Search<'s> {
    source: &'s [u8],
    left: usize,
}

impl Search<'_> {
    /// The range of the first `value` that starts from `from` on, at most `reach` bytes behind it.
    fn find(&mut self, value: &[u8], from: usize, reach: usize) -> Option<(usize, usize)> {
        let first = value.first()?;
        let count = reach.saturating_add(1).min(self.left);
        let end = from.saturating_add(count).min(self.source.len());
        let near = self.source.get(from..end)?;
        // Reads many bytes at once, and most pieces that the writer dropped end here.
        if !near.contains(first) {
            self.left -= near.len();
            return None;
        }
        let mut read = 0;
        for (at, _) in near.iter().enumerate().filter(|(_, byte)| *byte == first) {
            self.left = self.left.saturating_sub(at - read);
            read = at;
            if self.left == 0 {
                return None;
            }
            if let Some(end) = self.end_of(value, from + at) {
                return Some((from + at, end));
            }
        }
        self.left = self.left.saturating_sub(near.len() - read);
        None
    }

    /// Where the `value` that starts at `start` ends, if it is there. A line break in it can take the marks of the
    /// containers around it, and any other byte a backslash.
    fn end_of(&mut self, value: &[u8], start: usize) -> Option<usize> {
        let rest = self.source.get(start..)?;
        if rest.starts_with(value) {
            return Some(start + value.len());
        }
        let mut end = 0;
        for byte in value {
            self.left = self.left.saturating_sub(1);
            if byte.is_ascii_whitespace() {
                let marks = rest.get(end..)?.iter();
                end += marks
                    .take_while(|b| b.is_ascii_whitespace() || **b == b'>')
                    .count();
            } else if rest.get(end) == Some(byte) {
                end += 1;
            } else if rest.get(end) == Some(&b'\\') && rest.get(end + 1) == Some(byte) {
                end += 2;
            } else {
                return None;
            }
        }
        Some(start + end)
    }
}

/// Where a copied source or a target stands.
#[derive(Debug)]
struct Placed {
    start: usize,
    end: usize,
    /// The node of the tree whose target it is, or `None` for a copied source.
    target: Option<usize>,
}

/// Where the nodes of a written source come from.
#[derive(Debug, Default)]
pub(super) struct Origins {
    /// In the order of the source.
    placed: Vec<Placed>,
}

impl Origins {
    /// Those of `source`, a write of `doc` whose citations have the sources `copied`.
    pub(super) fn of(doc: V<'_>, copied: &HashSet<&str>, source: &str) -> Self {
        if can_copy_links(doc, copied) {
            Self::placed_in(Pieces::default(), doc, source)
        } else {
            Self::default()
        }
    }

    /// Those of `source`, a write of `doc`, by which its names are told from those that a copied source or a text gives.
    pub(super) fn of_names(doc: V<'_>, source: &str) -> Self {
        let pieces = Pieces {
            with_texts: true,
            ..Pieces::default()
        };
        Self::placed_in(pieces, doc, source)
    }

    fn placed_in<'t>(mut pieces: Pieces<'t>, doc: V<'t>, source: &str) -> Self {
        let mut origins = Self::default();
        pieces.enter(doc);
        let mut search = Search {
            source: source.as_bytes(),
            left: EFFORT * source.len(),
        };
        let (mut from, mut reach) = (0, REACH);
        for piece in pieces.list {
            let Piece { value, owner, .. } = piece;
            // The blanks at the ends of a value can be dropped with its line.
            let value = value.trim().as_bytes();
            let is_beside = owner == Owner::Beside;
            let found = search.find(value, from, if is_beside { BESIDE } else { reach });
            let Some((start, end)) = found else {
                reach += if is_beside { 0 } else { 2 * value.len() };
                continue;
            };
            (from, reach) = (end, REACH);
            let target = match owner {
                Owner::Copied => None,
                Owner::Target(node) => Some(node),
                Owner::Beside | Owner::Other => continue,
            };
            let (before, behind) = piece.around;
            origins.placed.push(Placed {
                start: start + before,
                end: end - behind,
                target,
            });
        }
        origins
    }

    /// The last one that starts at or before `at`.
    fn last_at(&self, at: usize) -> Option<&Placed> {
        let behind = self.placed.partition_point(|placed| placed.start <= at);
        self.placed.get(behind.checked_sub(1)?)
    }

    fn is_copied_at(&self, at: usize) -> bool {
        let placed = self.last_at(at);
        placed.is_some_and(|placed| placed.target.is_none() && placed.end > at)
    }

    /// Whether the read name `node` starts in a copied source or a text. One of the tree that they lengthen starts
    /// in front of them.
    pub(super) fn is_copied_name(&self, node: V<'_>) -> bool {
        node.offsets()
            .is_some_and(|(start, _)| self.is_copied_at(start))
    }

    /// The last one in `node`, which holds its target: a copied bracket can open a link that ends in one of the tree.
    fn last_in(&self, node: V<'_>) -> Option<&Placed> {
        let (start, end) = node.offsets().filter(|_| is_pointing(kind(node)))?;
        let placed = self.last_at(end.checked_sub(1)?)?;
        (placed.end > start).then_some(placed)
    }

    /// The identity of the link or image of the tree whose target the read `node` has, where that is known.
    pub(super) fn owner_of(&self, node: V<'_>) -> Option<usize> {
        self.last_in(node)?.target
    }

    /// Whether a copied source gives the read `node`, an inline node or a definition. A block can start with such a
    /// source and still be the one of the tree.
    pub(super) fn is_copied(&self, node: V<'_>) -> bool {
        let kind = kind(node);
        let is_copyable = is_inline_node(kind) || kind == NodeKind::LinkReferenceDefinition;
        if self.placed.is_empty() || !is_copyable {
            return false;
        }
        let last = self.last_in(node);
        if last.is_some_and(|placed| placed.target.is_some()) {
            return false;
        }
        if is_pointing(kind) && s(node, "key").is_none() {
            return last.is_some();
        }
        let range = node.offsets();
        range.is_some_and(|(start, end)| {
            self.is_copied_at(start) || end > 0 && self.is_copied_at(end - 1)
        })
    }
}
