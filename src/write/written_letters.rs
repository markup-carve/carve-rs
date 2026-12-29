//! The letters that the source holds for an inline node, without those of the nodes in it. A text that reads as markup
//! holds the same as that markup, so equal nodes behind the same letters stand at one place of the source.

use super::grammar::delimiter;
use super::node::{attrs, classes, key_values, kind, s, text};
use super::note_pairs::writes_fallback;
use crate::ast::NodeKind;
use crate::view::V;
use smallvec::SmallVec;
use std::ops::Range;

/// Where a node stands in the written letters.
#[derive(Debug, Clone, Default)]
pub(super) struct WrittenPlace {
    /// The letters up to its start, and up to its end without its target and attributes.
    pub(super) letters: Range<usize>,
    /// How many signs of the tree stand in front of it.
    pub(super) signs: usize,
}

/// What the source holds for the nodes of a tree, but for the marks of these.
#[derive(Debug, Default)]
pub(super) struct Written {
    /// The letters, and the percent signs.
    pub(super) letters: Vec<char>,
    /// The other signs, each with the number of letters in front of it.
    pub(super) signs: Vec<(usize, char)>,
    pub(super) places: Vec<WrittenPlace>,
}

type Parts<'t> = SmallVec<[&'t str; 2]>;

fn first_of<'t>(node: V<'t>, fields: [&str; 2]) -> Option<&'t str> {
    fields.iter().find_map(|field| s(node, field))
}

/// The parts of the source that a node gives by itself in front of the nodes in it.
fn parts_before(node: V<'_>) -> Parts<'_> {
    let some = |fields: &[&str]| fields.iter().filter_map(|field| s(node, field)).collect();
    match kind(node) {
        NodeKind::Text
        | NodeKind::Code
        | NodeKind::Math
        | NodeKind::LiteralInline
        | NodeKind::CriticComment => some(&["value"]),
        NodeKind::Comment => comment_parts(node),
        NodeKind::CodeBlock => some(&["syntax", "value"]),
        NodeKind::RawInline | NodeKind::RawBlock => some(&["value", "format"]),
        NodeKind::Mention => some(&["target"]),
        NodeKind::Tag | NodeKind::Symbol | NodeKind::SnippetUse => some(&["name"]),
        NodeKind::FootnoteRef | NodeKind::Abbreviation => some(&["key"]),
        NodeKind::CitationGroup => some(&["raw"]),
        NodeKind::Autolink => autolink_part(node).into_iter().collect(),
        NodeKind::Xref => first_of(node, ["key", "href"]).into_iter().collect(),
        NodeKind::InlineExtension => extension_parts(node),
        NodeKind::Image => some(&["alt"]),
        _ => Parts::new(),
    }
}

/// Those behind the nodes in it. `is_empty_pair` tells whether `node` is a pair whose content writes nothing.
fn parts_behind(node: V<'_>, is_empty_pair: impl FnOnce() -> bool) -> Parts<'_> {
    let mut parts = match kind(node) {
        NodeKind::Image => {
            let target = first_of(node, ["key", "src"]).into_iter();
            target.chain(s(node, "tooltip")).collect()
        }
        NodeKind::Link => target_parts(node),
        _ => Parts::new(),
    };
    parts.extend(attribute_parts(node, is_empty_pair));
    parts
}

/// How many letters stand in front of the nodes in `node`.
pub(super) fn letters_before(node: V<'_>) -> usize {
    parts_before(node).into_iter().map(letters).sum()
}

/// How many letters stand behind the nodes in `node`. `is_empty_pair` tells whether it is a pair whose content writes
/// nothing.
pub(super) fn letters_behind(node: V<'_>, is_empty_pair: impl FnOnce() -> bool) -> usize {
    let parts = parts_behind(node, is_empty_pair);
    parts.into_iter().map(letters).sum()
}

/// Adds the letters that [`letters_before`] counts.
pub(super) fn add_letters_before(node: V<'_>, all: &mut Vec<char>) {
    add_letters(&parts_before(node), all);
}

/// Adds the letters that [`letters_behind`] counts.
pub(super) fn add_letters_behind(node: V<'_>, is_empty_pair: bool, all: &mut Vec<char>) {
    add_letters(&parts_behind(node, || is_empty_pair), all);
}

fn add_letters(parts: &[&str], all: &mut Vec<char>) {
    let chars = parts.iter().flat_map(|part| part.chars());
    all.extend(chars.filter(|c| c.is_alphanumeric()));
}

/// Tells for each pair of a walk in document order whether its content writes nothing, as `holds_nothing` does, without
/// a second walk of that content.
#[derive(Debug, Default)]
pub(super) struct Filled {
    /// How many nodes so far write something by themselves.
    count: usize,
}

impl Filled {
    /// Enters `node`. The result goes to [`Self::is_empty_pair`] behind its content.
    pub(super) fn enter(&mut self, node: V<'_>) -> usize {
        let writes = match kind(node) {
            NodeKind::Text => !text(node).is_empty(),
            NodeKind::SmallCaps => false,
            NodeKind::InlineExtension => !writes_fallback(node),
            other => delimiter(other).is_none(),
        };
        self.count += usize::from(writes);
        self.count
    }

    pub(super) fn is_empty_pair(&self, node: V<'_>, entered: usize) -> bool {
        self.count == entered && delimiter(kind(node)).is_some()
    }
}

/// Whether the writer writes the attribute block of this node (C2-I-036, C2-W-117). The one behind an abbreviation
/// reads as text, so its letters are in the source. A pair without content has no block either.
fn holds_attributes(node: V<'_>) -> bool {
    let is_lost_extension = kind(node) == NodeKind::InlineExtension && writes_fallback(node);
    !is_lost_extension
        && !matches!(
            kind(node),
            NodeKind::CitationGroup
                | NodeKind::Comment
                | NodeKind::HardBreak
                | NodeKind::Mention
                | NodeKind::NonBreakingSpace
                | NodeKind::RawInline
                | NodeKind::Ruby
                | NodeKind::SmallCaps
                | NodeKind::SmartPunctuation
                | NodeKind::SoftBreak
                | NodeKind::Tag
                | NodeKind::Text
                | NodeKind::Xref
        )
}

/// A node whose content is not over.
#[derive(Debug)]
struct Open<'t> {
    index: usize,
    node: V<'t>,
    /// Whether the source holds the letters of the node by itself.
    is_held: bool,
    /// What [`Filled`] gave for it.
    entered: usize,
}

/// Collects what the source holds for the nodes of a walk in document order.
#[derive(Debug, Default)]
pub(super) struct WrittenLetters<'t> {
    written: Written,
    /// The nodes around the place.
    open: Vec<Open<'t>>,
    filled: Filled,
}

impl<'t> WrittenLetters<'t> {
    /// Leaves each node below `above` and enters the next one, which has the index `index`. Gives how many letters stand in
    /// front of it. `is_held` tells whether the source holds the letters of `node` by itself.
    pub(super) fn enter(&mut self, at: (usize, usize), node: V<'t>, is_held: bool) -> usize {
        let (index, above) = at;
        self.leave(Some(above));
        let place = self.written.letters.len();
        let signs = self.written.signs.len();
        self.written.places.push(WrittenPlace {
            letters: place..place,
            signs,
        });
        if is_held {
            self.add(&parts_before(node));
        }
        let entered = self.filled.enter(node);
        self.open.push(Open {
            index,
            node,
            is_held,
            entered,
        });
        place
    }

    fn leave(&mut self, above: Option<usize>) {
        while let Some(open) = self.open.pop_if(|open| Some(open.index) != above) {
            if let Some(place) = self.written.places.get_mut(open.index) {
                place.letters.end = self.written.letters.len();
            }
            if open.is_held {
                let is_empty_pair = || self.filled.is_empty_pair(open.node, open.entered);
                let behind = parts_behind(open.node, is_empty_pair);
                self.add(&behind);
            }
        }
    }

    fn add(&mut self, parts: &[&str]) {
        for c in parts.iter().flat_map(|part| part.chars()) {
            if is_kept(c) {
                self.written.letters.push(c);
            } else if is_sign(c) {
                let place = self.written.letters.len();
                self.written.signs.push((place, c));
            }
        }
    }

    /// Those of the whole walk, which is over.
    pub(super) fn all(mut self) -> Written {
        self.leave(None);
        self.written
    }
}

/// The value of a comment between its percent signs.
fn comment_parts(node: V<'_>) -> Parts<'_> {
    let (open, close) = match s(node, "form") {
        Some("line") => ("%%", ""),
        Some("block") => ("%%%", "%%%"),
        _ => ("%", "%"),
    };
    let value = s(node, "value").unwrap_or_default();
    [open, value, close].into_iter().collect()
}

/// A mail address stands without its scheme where the link has a text.
fn autolink_part(link: V<'_>) -> Option<&str> {
    let href = s(link, "href");
    let address = href.and_then(|href| href.strip_prefix("mailto:"));
    address.filter(|_| s(link, "text").is_some()).or(href)
}

/// Only the fallback stands for an extension without a source. The writer copies a source, so the letters of the body
/// are the ones of the nodes that it reads as.
fn extension_parts(node: V<'_>) -> Parts<'_> {
    if writes_fallback(node) {
        return Parts::new();
    }
    let source = node.get("source");
    let body = source.and_then(|source| s(source, "body"));
    let name = s(source.unwrap_or(node), "name");
    name.into_iter().chain(body).collect()
}

/// A link by its own text has no target in the source.
fn target_parts(link: V<'_>) -> Parts<'_> {
    let parts = match (s(link, "key"), s(link, "refForm")) {
        (Some(_), Some("collapsed" | "shortcut")) => [None, None],
        (Some(key), _) => [Some(key), None],
        (None, _) => ["href", "tooltip"].map(|field| s(link, field)),
    };
    parts.into_iter().flatten().collect()
}

fn attribute_parts(node: V<'_>, is_empty_pair: impl FnOnce() -> bool) -> Parts<'_> {
    let (lang, attrs) = (s(node, "lang"), attrs(node));
    let has_any = lang.is_some() || attrs.is_some();
    if !has_any || !holds_attributes(node) || is_empty_pair() {
        return Parts::new();
    }
    let mut parts: Parts<'_> = lang.into_iter().collect();
    if let Some(attrs) = attrs {
        parts.extend(s(attrs, "id"));
        parts.extend(classes(node));
        parts.extend(key_values(node).into_iter().flat_map(<[&str; 2]>::from));
    }
    parts
}

/// How many letters `value` holds.
fn letters(value: &str) -> usize {
    if value.is_ascii() {
        return value.bytes().filter(u8::is_ascii_alphanumeric).count();
    }
    value.chars().filter(|c| c.is_alphanumeric()).count()
}

/// Whether the writer keeps `c` as it is: a letter, or the percent sign that tells an empty comment from what is beside it.
pub(super) fn is_kept(c: char) -> bool {
    c == '%' || c.is_alphanumeric()
}

/// Whether `c` is no letter and stands in the source as often as in the tree, but for the marks of the nodes.
pub(super) fn is_sign(c: char) -> bool {
    !is_kept(c) && !c.is_whitespace() && !matches!(c, '\\' | '>')
}
