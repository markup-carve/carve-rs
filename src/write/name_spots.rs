//! C2-W-117: a source that the writer copies, a text or an attribute can give a name that is none of the tree. The letters
//! and the signs of the names that the tree and its source share tell for each name of the source what of the tree gave it.

use super::inline::is_inline_node;
use super::live_text::SharedLetters;
use super::lost_names::{Names, sign_of};
use super::node::{attrs, kind, name_field, s};
use super::written_letters::{all_parts, parts_before, parts_behind};
use crate::ast::NodeKind;
use crate::view::V;
use std::collections::HashMap;

/// What a mention and a tag start with.
const SIGNS: [char; 2] = ['@', '#'];

/// How many characters behind a sign tell it from another one.
const BESIDE: usize = 16;

fn is_kept(c: char) -> bool {
    c.is_alphanumeric() || SIGNS.contains(&c)
}

fn id_of(node: V<'_>) -> Option<&str> {
    s(attrs(node)?, "id")
}

/// The body of a block extension, which the writer copies.
fn copied_body(node: V<'_>) -> Option<&str> {
    let source = node.get("source")?;
    let is_block = kind(node) == NodeKind::BlockExtension;
    s(source, "body").filter(|_| is_block)
}

/// What a block writes in front of its content but for its attributes. No name of the source stands there.
fn block_parts(node: V<'_>) -> impl Iterator<Item = &str> {
    let fields: &[&str] = match kind(node) {
        NodeKind::Admonition => &["kind"],
        NodeKind::AbbreviationDef => &["key", "expansion"],
        NodeKind::CitationDefinition | NodeKind::Footnote => &["key"],
        NodeKind::Frontmatter => &["value"],
        NodeKind::Include => &["path", "section"],
        NodeKind::LinkReferenceDefinition => &["key", "href", "tooltip"],
        NodeKind::SnippetDefinition => &["name"],
        _ => &[],
    };
    fields.iter().filter_map(move |field| s(node, field))
}

/// Whether `node`, which is no name, can give one in the source.
pub(super) fn gives_name(node: V<'_>) -> bool {
    let mut parts = all_parts(node).chain(copied_body(node));
    name_field(node).is_none() && (parts.any(|part| part.contains(SIGNS)) || id_of(node).is_some())
}

/// What stands in front of a sign.
#[derive(Clone, Copy)]
enum Before {
    /// It is not known.
    Any,
    /// The part that holds the sign.
    Char(char),
    /// The start of an attribute or a target.
    Opener,
}

/// A sign that is not the one of a name of the tree.
struct Sign<'t> {
    /// Where it stands in the letters and signs of the tree.
    at: usize,
    before: Before,
    /// What the part that holds it has behind it.
    behind: &'t str,
}

impl Sign<'_> {
    /// Whether the sign at the byte `at` of `source` can be this one, by what stands beside both. The writer can leave out
    /// an attribute, and then an equal name must not stand for it.
    fn is_at(&self, source: &str, at: usize) -> bool {
        let (front, rest) = source.split_at_checked(at).unwrap_or_default();
        let last = front.chars().next_back();
        let is_before = match self.before {
            Before::Any => true,
            Before::Char(c) if c.is_whitespace() => last.is_none_or(char::is_whitespace),
            Before::Char(c) => last == Some(c),
            Before::Opener => last.is_some_and(|last| "\"'=.{(<[".contains(last)),
        };
        // An escape or a line end can make the rest of the two differ.
        let is_open = |(a, b): &(char, char)| !a.is_whitespace() && *b != '\\';
        let mut pairs = self.behind.chars().zip(rest.chars().skip(1)).take(BESIDE);
        is_before && pairs.by_ref().take_while(is_open).all(|(a, b)| a == b)
    }
}

/// The letters and signs that the source holds for a tree, in its order.
#[derive(Default)]
pub(super) struct TreeLetters<'t> {
    letters: Vec<char>,
    signs: Vec<Sign<'t>>,
}

impl<'t> TreeLetters<'t> {
    pub(super) const fn len(&self) -> usize {
        self.letters.len()
    }

    /// Adds those in front of the nodes in `node`. The attributes of a block stand there too.
    pub(super) fn add_before(&mut self, node: V<'t>) {
        if let Some(field) = name_field(node) {
            self.letters.push(sign_of(field));
            return self.add_letters(s(node, field).unwrap_or_default());
        }
        if !is_inline_node(kind(node)) {
            if id_of(node).is_some() {
                self.letters.push('#');
            }
            let attributes = parts_behind(node, || false).into_iter();
            attributes
                .chain(block_parts(node))
                .for_each(|part| self.add_letters(part));
        }
        for part in parts_before(node).into_iter().chain(copied_body(node)) {
            self.add(part, Before::Any);
        }
    }

    pub(super) fn add_behind(&mut self, node: V<'t>, is_empty_pair: bool) {
        if !is_inline_node(kind(node)) {
            return;
        }
        let id = id_of(node);
        for part in parts_behind(node, || is_empty_pair) {
            if Some(part) == id {
                self.add_sign('#', Before::Opener, part);
            }
            self.add(part, Before::Opener);
        }
    }

    fn add_letters(&mut self, part: &str) {
        self.letters.extend(part.chars().filter(|c| is_kept(*c)));
    }

    fn add_sign(&mut self, sign: char, before: Before, behind: &'t str) {
        self.signs.push(Sign {
            at: self.letters.len(),
            before,
            behind,
        });
        self.letters.push(sign);
    }

    /// Adds a part that starts behind `before`.
    fn add(&mut self, part: &'t str, mut before: Before) {
        for (at, c) in part.char_indices() {
            if SIGNS.contains(&c) {
                self.add_sign(c, before, part.get(at + 1..).unwrap_or_default());
            } else if c.is_alphanumeric() {
                self.letters.push(c);
            }
            before = Before::Char(c);
        }
    }

    /// Gives each name of the tree and of its source `text` its spot, where it is known, and takes out those of the source
    /// that something else gave.
    pub(super) fn align(&self, tree: &mut Names<'_>, (found, text): (&mut Names<'_>, &str)) {
        let kept = text.char_indices().filter(|(_, c)| is_kept(*c));
        let (places, letters): (Vec<usize>, Vec<char>) = kept.unzip();
        let shared = SharedLetters::of(&self.letters, &letters);
        let known = |(spot, is_shared): (usize, bool)| is_shared.then_some(spot);
        tree.set_spots(|name| known(shared.left_place(name.start?)));
        found.set_spots(|name| {
            let start = name.start_in(text)?;
            known(shared.right_place(places.partition_point(|place| *place < start)))
        });
        let signs = self.signs.iter();
        let signs: HashMap<usize, &Sign<'_>> = signs
            .filter_map(|sign| Some((known(shared.left_place(sign.at))?, sign)))
            .collect();
        found.leave_out_others(tree, |spot, start| {
            signs.get(&spot).is_some_and(|sign| sign.is_at(text, start))
        });
    }
}
