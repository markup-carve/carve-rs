//! The letters that the source holds for an inline node, without those of the nodes in it. A text that reads as markup
//! holds the same as that markup, so equal nodes behind the same letters stand at one place of the source.

use super::inline::holds_nothing;
use super::node::{attrs, classes, key_values, kind, s};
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

/// The parts of the source that a node gives by itself: those in front of the nodes in it, and those behind them.
#[derive(Debug, Default)]
struct OwnParts<'t> {
    before: Parts<'t>,
    behind: Parts<'t>,
}

impl<'t> OwnParts<'t> {
    fn of(node: V<'t>) -> Self {
        let some = |fields: &[&str]| fields.iter().filter_map(|field| s(node, field)).collect();
        let first = |fields: [&str; 2]| fields.iter().find_map(|field| s(node, field));
        let (before, mut behind) = match kind(node) {
            NodeKind::Text
            | NodeKind::Code
            | NodeKind::Math
            | NodeKind::LiteralInline
            | NodeKind::CriticComment => (some(&["value"]), Parts::new()),
            NodeKind::Comment => (comment_parts(node), Parts::new()),
            NodeKind::CodeBlock => (some(&["syntax", "value"]), Parts::new()),
            NodeKind::RawInline | NodeKind::RawBlock => (some(&["value", "format"]), Parts::new()),
            NodeKind::Mention => (some(&["target"]), Parts::new()),
            NodeKind::Tag | NodeKind::Symbol | NodeKind::SnippetUse => {
                (some(&["name"]), Parts::new())
            }
            NodeKind::FootnoteRef | NodeKind::Abbreviation => (some(&["key"]), Parts::new()),
            NodeKind::CitationGroup => (some(&["raw"]), Parts::new()),
            NodeKind::Autolink => (autolink_part(node).into_iter().collect(), Parts::new()),
            NodeKind::Xref => (first(["key", "href"]).into_iter().collect(), Parts::new()),
            NodeKind::InlineExtension => (extension_parts(node), Parts::new()),
            NodeKind::Image => {
                let target = first(["key", "src"]).into_iter();
                (some(&["alt"]), target.chain(s(node, "tooltip")).collect())
            }
            NodeKind::Link => (Parts::new(), target_parts(node)),
            _ => (Parts::new(), Parts::new()),
        };
        behind.extend(attribute_parts(node));
        Self { before, behind }
    }
}

/// How many letters stand in front of the nodes in a node, and how many behind them.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct OwnLetters {
    pub(super) before: usize,
    pub(super) behind: usize,
}

impl OwnLetters {
    pub(super) fn of(node: V<'_>) -> Self {
        let OwnParts { before, behind } = OwnParts::of(node);
        let count = |parts: Parts<'_>| parts.into_iter().map(|part| letters(part).count()).sum();
        Self {
            before: count(before),
            behind: count(behind),
        }
    }
}

/// Whether the writer writes the attribute block of this node (C2-I-036, C2-W-117). The one behind an abbreviation
/// reads as text, so its letters are in the source.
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
        && !holds_nothing(node)
}

/// Collects what the source holds for the nodes of a walk in document order.
#[derive(Debug, Default)]
pub(super) struct WrittenLetters<'t> {
    written: Written,
    /// The indexes of the nodes around the place, with the parts behind the nodes in them.
    open: Vec<(usize, Parts<'t>)>,
}

impl<'t> WrittenLetters<'t> {
    /// Leaves each node below `above` and enters the next one, which has the index `index`. Gives how many letters stand in
    /// front of it. The source holds the letters of `node`, or none by itself.
    pub(super) fn enter(&mut self, index: usize, above: usize, node: Option<V<'t>>) -> usize {
        self.leave(Some(above));
        let place = self.written.letters.len();
        let signs = self.written.signs.len();
        self.written.places.push(WrittenPlace {
            letters: place..place,
            signs,
        });
        let OwnParts { before, behind } = node.map(OwnParts::of).unwrap_or_default();
        self.add(&before);
        self.open.push((index, behind));
        place
    }

    fn leave(&mut self, above: Option<usize>) {
        while let Some((index, behind)) = self.open.pop_if(|(index, _)| Some(*index) != above) {
            if let Some(place) = self.written.places.get_mut(index) {
                place.letters.end = self.written.letters.len();
            }
            self.add(&behind);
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

/// The attributes are collected first, as the search for content in a pair costs more.
fn attribute_parts(node: V<'_>) -> Parts<'_> {
    let mut parts: Parts<'_> = s(node, "lang").into_iter().collect();
    if let Some(attrs) = attrs(node) {
        parts.extend(s(attrs, "id"));
        parts.extend(classes(node));
        parts.extend(key_values(node).into_iter().flat_map(<[&str; 2]>::from));
    }
    if !parts.is_empty() && !holds_attributes(node) {
        parts.clear();
    }
    parts
}

fn letters(value: &str) -> impl Iterator<Item = char> + '_ {
    value.chars().filter(|c| c.is_alphanumeric())
}

/// Whether the writer keeps `c` as it is: a letter, or the percent sign that tells an empty comment from what is beside it.
pub(super) fn is_kept(c: char) -> bool {
    c == '%' || c.is_alphanumeric()
}

/// Whether `c` is no letter and stands in the source as often as in the tree, but for the marks of the nodes.
pub(super) fn is_sign(c: char) -> bool {
    !is_kept(c) && !c.is_whitespace() && !matches!(c, '\\' | '>')
}
