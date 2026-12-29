//! How many letters the source holds for an inline node, without those of the nodes in it. A text that reads as markup
//! holds as many as that markup, so equal nodes behind equally many letters stand at one place of the source.

use super::inline::holds_nothing;
use super::node::{attrs, classes, key_values, kind, s};
use super::note_pairs::writes_fallback;
use crate::ast::NodeKind;
use crate::view::V;

/// The letters in front of the nodes in a node, and those behind them.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct OwnLetters {
    pub(super) before: usize,
    pub(super) behind: usize,
}

impl OwnLetters {
    pub(super) fn of(node: V<'_>) -> Self {
        let count = |fields: &[&str]| fields.iter().map(|field| letters(s(node, field))).sum();
        let first = |fields: [&str; 2]| letters(fields.iter().find_map(|field| s(node, field)));
        let (before, behind) = match kind(node) {
            NodeKind::Text
            | NodeKind::Code
            | NodeKind::Math
            | NodeKind::LiteralInline
            | NodeKind::Comment
            | NodeKind::CriticComment => (count(&["value"]), 0),
            NodeKind::CodeBlock => (count(&["syntax", "value"]), 0),
            NodeKind::RawInline | NodeKind::RawBlock => (count(&["value", "format"]), 0),
            NodeKind::Mention => (count(&["target"]), 0),
            NodeKind::Tag | NodeKind::Symbol | NodeKind::SnippetUse => (count(&["name"]), 0),
            NodeKind::FootnoteRef | NodeKind::Abbreviation => (count(&["key"]), 0),
            NodeKind::CitationGroup => (count(&["raw"]), 0),
            NodeKind::Autolink => (autolink_letters(node), 0),
            NodeKind::Xref => (first(["key", "href"]), 0),
            NodeKind::InlineExtension => (extension_letters(node), 0),
            NodeKind::Image => (count(&["alt"]), first(["key", "src"]) + count(&["tooltip"])),
            NodeKind::Link => (0, target_letters(node)),
            _ => (0, 0),
        };
        Self {
            before,
            behind: behind + held_attribute_letters(node),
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

/// The letters up to a place of a walk in document order.
#[derive(Debug, Default)]
pub(super) struct LetterCount {
    count: usize,
    /// The indexes of the nodes around the place, with the letters behind the nodes in them.
    open: Vec<(usize, usize)>,
}

impl LetterCount {
    /// Leaves each node below `above` and gives the place of the node `index`, which has the letters `own`.
    pub(super) fn enter(&mut self, index: usize, above: usize, own: OwnLetters) -> usize {
        while let Some((_, behind)) = self.open.pop_if(|(index, _)| *index != above) {
            self.count += behind;
        }
        let place = self.count;
        self.count += own.before;
        self.open.push((index, own.behind));
        place
    }

    /// The letters of the whole walk, which is over.
    pub(super) fn total(self) -> usize {
        let behind: usize = self.open.into_iter().map(|(_, behind)| behind).sum();
        self.count + behind
    }
}

/// A mail address stands without its scheme where the link has a text.
fn autolink_letters(link: V<'_>) -> usize {
    let href = s(link, "href");
    let address = href.and_then(|href| href.strip_prefix("mailto:"));
    letters(address.filter(|_| s(link, "text").is_some()).or(href))
}

/// Only the fallback stands for an extension without a source. The writer copies a source, so the letters of the body
/// are the ones of the nodes that it reads as.
fn extension_letters(node: V<'_>) -> usize {
    if writes_fallback(node) {
        return 0;
    }
    let source = node.get("source");
    let body = source.map_or(0, |source| letters(s(source, "body")));
    letters(s(source.unwrap_or(node), "name")) + body
}

/// A link by its own text has no target in the source.
fn target_letters(link: V<'_>) -> usize {
    match (s(link, "key"), s(link, "refForm")) {
        (Some(_), Some("collapsed" | "shortcut")) => 0,
        (Some(key), _) => letters(Some(key)),
        (None, _) => letters(s(link, "href")) + letters(s(link, "tooltip")),
    }
}

/// The attributes are counted first, as the search for content in a pair costs more.
fn held_attribute_letters(node: V<'_>) -> usize {
    let count = attribute_letters(node);
    if count > 0 && holds_attributes(node) {
        count
    } else {
        0
    }
}

fn attribute_letters(node: V<'_>) -> usize {
    let lang = letters(s(node, "lang"));
    let Some(attrs) = attrs(node) else {
        return lang;
    };
    let classes: usize = classes(node).into_iter().map(|c| letters(Some(c))).sum();
    let values = key_values(node).into_iter();
    let values: usize = values
        .map(|(key, value)| letters(Some(key)) + letters(Some(value)))
        .sum();
    lang + letters(s(attrs, "id")) + classes + values
}

fn letters(value: Option<&str>) -> usize {
    let letters = value.unwrap_or_default().chars();
    letters.filter(|c| c.is_alphanumeric()).count()
}
