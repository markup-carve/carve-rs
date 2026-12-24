//! `smartTypographyTree` (C2-T-061): literal Unicode punctuation in the prose text of a fresh tree.

mod json_slots;
mod prose;

use super::extension::ExtensionDeclaration;
use super::extensions::{QuoteCharacters, quote_glyphs_for_locale};
use super::{Error, Tree, TreeReadOptions};
use crate::ast::owned::{Node, SlotMut};
use crate::ast::{CommentForm, SmartPunctuationKind};
use crate::quote_rule::Next;
use prose::{Context, Previous};

/// The options of [`smart_typography_tree`].
#[derive(Debug, Clone, Copy, Default)]
#[non_exhaustive]
pub struct TreeTypographyOptions<'a> {
    /// The quote locale, matched as `carve.smartQuotes` matches it; English by default (C2-X-075).
    pub locale: Option<&'a str>,
    /// Host extension declarations the input tree is checked with.
    pub extensions: &'a [ExtensionDeclaration],
}

/// `smartTypographyTree`: a fresh tree whose prose text carries literal quotes, dashes and
/// ellipses (C2-T-061). Code, raw, math, autolink, destination and attribute text is unchanged,
/// and so are URL tokens in prose and existing `smart_punctuation` nodes.
///
/// # Errors
///
/// [`Error::Tree`] when the input tree is refused as [`super::validate_tree`] refuses it.
pub fn smart_typography_tree(
    tree: &Tree,
    options: TreeTypographyOptions<'_>,
) -> Result<Tree, Error> {
    let read = TreeReadOptions {
        extensions: options.extensions,
        ..TreeReadOptions::default()
    };
    super::validate_tree(tree, &read)?;
    let quotes = quote_glyphs_for_locale(options.locale.unwrap_or("en"));
    let mut root = Node::Document(Box::new(tree.document().clone()));
    transform_node(&mut root, quotes, &mut Context::default());
    match root {
        Node::Document(document) => Tree::from_owned(*document, tree.top.clone()),
        _ => Err(Error::option("tree", "the root is no document")),
    }
}

/// Rewrites the text of one node slot: adjacent text nodes are read as one text.
fn transform_list(children: &mut [Node], quotes: &QuoteCharacters) {
    let following = following_characters(children);
    let mut context = Context::default();
    let mut index = 0;
    while index < children.len() {
        let end = text_run_end(children, index);
        if end == index {
            if let Some(node) = children.get_mut(index) {
                transform_node(node, quotes, &mut context);
            }
            index += 1;
            continue;
        }
        let next = following.get(end - 1).copied().unwrap_or_default();
        if let Some(run) = children.get_mut(index..end) {
            transform_text_run(run, quotes, &mut context, next);
            for node in run {
                transform_slots(node, quotes);
            }
        }
        index = end;
    }
}

fn text_run_end(children: &[Node], from: usize) -> usize {
    from + children.get(from..).map_or(0, |rest| {
        rest.iter()
            .take_while(|node| matches!(node, Node::Text(_)))
            .count()
    })
}

fn transform_text_run(
    run: &mut [Node],
    quotes: &QuoteCharacters,
    context: &mut Context,
    following: Next,
) {
    let mut joined = String::new();
    let mut cuts = Vec::with_capacity(run.len().saturating_sub(1));
    for (at, node) in run.iter().enumerate() {
        if at > 0 {
            cuts.push(joined.len());
        }
        if let Node::Text(text) = node {
            joined.push_str(&text.value);
        }
    }
    let rewritten = prose::rewrite(&joined, &cuts, quotes, context, following);
    let mut start = 0;
    for (at, node) in run.iter_mut().enumerate() {
        let finish = rewritten
            .cuts
            .get(at)
            .copied()
            .unwrap_or(rewritten.text.len());
        let piece = rewritten.text.get(start..finish).unwrap_or_default();
        if let Node::Text(text) = node
            && *text.value != *piece
        {
            text.value = piece.into();
        }
        start = finish;
    }
}

/// What a quote sees behind each child, past braced comments and empty text (C2-I-104).
fn following_characters(children: &[Node]) -> Vec<Next> {
    let mut following = Vec::with_capacity(children.len());
    let mut next = Next::End;
    for child in children.iter().rev() {
        following.push(next);
        next = neighbor(child).unwrap_or(next);
    }
    following.reverse();
    following
}

/// What a quote directly before `node` sees, as the parser reads its source; none for a transparent node.
fn neighbor(node: &Node) -> Option<Next> {
    match node {
        Node::Comment(comment) if comment.form == CommentForm::Braced => None,
        Node::Text(text) => text.value.chars().next().map(Next::Char),
        // Only a line comment gets here: it takes the whitespace before it and runs to its line end.
        Node::NonBreakingSpace(_) | Node::SoftBreak(_) | Node::HardBreak(_) | Node::Comment(_) => {
            Some(Next::Char(' '))
        }
        Node::SmartPunctuation(mark) => {
            Some(mark.source.chars().next().map_or(Next::Node, Next::Char))
        }
        _ => Some(Next::Node),
    }
}

fn transform_node(node: &mut Node, quotes: &QuoteCharacters, context: &mut Context) {
    if let Node::Text(text) = node {
        let rewritten = prose::rewrite(&text.value, &[], quotes, context, Next::End);
        if *text.value != rewritten.text {
            text.value = rewritten.text.into();
        }
    } else {
        boundary_after(node, context);
    }
    transform_slots(node, quotes);
}

/// Each slot of a node is its own text: its quote state starts fresh.
fn transform_slots(node: &mut Node, quotes: &QuoteCharacters) {
    let document = matches!(node, Node::Document(_));
    node.for_each_slot_mut(&mut |slot| match slot {
        SlotMut::List(children) => transform_list(children, quotes),
        SlotMut::One(child) => transform_list(std::slice::from_mut(child), quotes),
        SlotMut::Json(value, key) => json_slots::transform(value, key, document, quotes),
        SlotMut::Metadata(value) => crate::ast::owned::with_typed_json_mut(value, |json| {
            json_slots::transform(json, "metadata", document, quotes);
        }),
        SlotMut::Locator(value) => crate::ast::owned::with_typed_json_mut(value, |json| {
            json_slots::transform(json, "locator", document, quotes);
        }),
    });
}

/// What a quote after a node that is no text sees.
fn boundary_after(node: &Node, context: &mut Context) {
    match node {
        Node::Comment(comment) if comment.form == CommentForm::Braced => return,
        Node::NonBreakingSpace(_) | Node::SoftBreak(_) | Node::HardBreak(_) => {
            context.previous = Previous::Char(' ');
        }
        Node::SmartPunctuation(mark)
            if matches!(
                mark.kind,
                SmartPunctuationKind::LeftDoubleQuote | SmartPunctuationKind::LeftSingleQuote
            ) =>
        {
            context.previous = mark
                .glyph
                .chars()
                .next_back()
                .map_or(Previous::Node, Previous::Char);
            context.converted_opener = true;
            return;
        }
        _ => context.previous = Previous::Node,
    }
    context.converted_opener = false;
}
