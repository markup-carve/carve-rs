//! C2-W-117: a source that the writer copies, a text or an attribute can give a name that is none of the tree. The signs
//! of the names in the tree and in its source tell for each name of the source what of the tree gave it: by their order
//! where both hold as many equal ones, else by the letters that the two share.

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

/// What a block writes in front of its content but for its attributes. The source has a name there only where it does not
/// hold the block.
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
    let mut parts = all_parts(node)
        .chain(copied_body(node))
        .chain(block_parts(node));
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

/// What of the tree a sign is of.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Giver {
    Name,
    /// What a block writes in front of its content.
    Block,
    Other,
}

/// A sign of the tree.
struct Sign<'t> {
    giver: Giver,
    mark: char,
    /// Where it stands in the letters and signs of the tree.
    at: usize,
    before: Before,
    /// What the part that holds it has behind it.
    behind: &'t str,
    /// Whether a letter of the next part can make a name longer in the source.
    is_longer: bool,
}

impl Sign<'_> {
    /// Whether the sign at the byte `at` of `source` can be this one, by what stands beside both. The writer can leave out
    /// an attribute, and then an equal name must not stand for it.
    fn is_at(&self, source: &str, at: usize) -> bool {
        let (front, rest) = source.split_at_checked(at).unwrap_or_default();
        let last = front.chars().next_back();
        let is_before = match self.before {
            _ if last == Some('\\') => true,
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
    /// Where the last name ends.
    name_end: usize,
}

impl<'t> TreeLetters<'t> {
    pub(super) const fn len(&self) -> usize {
        self.letters.len()
    }

    /// Adds those in front of the nodes in `node`. The attributes of a block stand there too.
    /// `has_syntax` tells whether the source holds the syntax of a code block, which is its first part.
    pub(super) fn add_before(&mut self, node: V<'t>, has_syntax: bool) {
        if let Some(field) = name_field(node) {
            let value = s(node, field).unwrap_or_default();
            self.add_sign(sign_of(field), (Giver::Name, Before::Any), value);
            self.letters.extend(value.chars().filter(|c| is_kept(*c)));
            self.name_end = self.letters.len();
            return;
        }
        if !is_inline_node(kind(node)) {
            self.add_block(node);
        }
        let mut parts = parts_before(node);
        if kind(node) == NodeKind::RawBlock {
            parts.reverse();
        }
        if !has_syntax && kind(node) == NodeKind::CodeBlock && s(node, "syntax").is_some() {
            parts.remove(0);
        }
        for part in parts.into_iter().chain(copied_body(node)) {
            self.add(part, (Giver::Other, Before::Any));
        }
    }

    fn add_block(&mut self, node: V<'t>) {
        let mut attributes = parts_behind(node, || false);
        // The language stands behind the other ones.
        if s(node, "lang").is_some() && !attributes.is_empty() {
            attributes.rotate_left(1);
        }
        self.add_attributes(node, attributes, Giver::Block);
        for part in block_parts(node) {
            self.add(part, (Giver::Block, Before::Any));
        }
    }

    pub(super) fn add_behind(&mut self, node: V<'t>, is_empty_pair: bool) {
        if is_inline_node(kind(node)) {
            let attributes = parts_behind(node, || is_empty_pair);
            self.add_attributes(node, attributes, Giver::Other);
        }
    }

    fn add_attributes(
        &mut self,
        node: V<'t>,
        attributes: impl IntoIterator<Item = &'t str>,
        giver: Giver,
    ) {
        let id = id_of(node);
        for part in attributes {
            if Some(part) == id {
                self.add_sign('#', (giver, Before::Opener), part);
            }
            self.add(part, (giver, Before::Opener));
        }
    }

    fn add_sign(&mut self, sign: char, (giver, before): (Giver, Before), behind: &'t str) {
        self.signs.push(Sign {
            giver,
            mark: sign,
            at: self.letters.len(),
            before,
            behind,
            is_longer: false,
        });
        self.letters.push(sign);
    }

    /// Adds a part that starts behind `before`.
    fn add(&mut self, part: &'t str, (giver, mut before): (Giver, Before)) {
        if part.starts_with(char::is_alphanumeric)
            && self.name_end == self.letters.len()
            && let Some(name) = self.signs.last_mut()
        {
            name.is_longer = true;
        }
        for (at, c) in part.char_indices() {
            if SIGNS.contains(&c) {
                let behind = part.get(at + 1..).unwrap_or_default();
                self.add_sign(c, (giver, before), behind);
            } else if c.is_alphanumeric() {
                self.letters.push(c);
            }
            before = Before::Char(c);
        }
    }

    /// Gives each name of the tree and of its source `text` its spot, where it is known, and takes out those of the source
    /// that something else gave.
    pub(super) fn align(&self, tree: &mut Names<'_>, (found, text): (&mut Names<'_>, &str)) {
        let mut spots = self.spots_by_order(text);
        let is_known = |spots: &Spots<'_>| {
            let mut starts = tree.starts();
            let mut found_starts = found.starts();
            starts.all(|start| spots.of_tree.contains_key(&start))
                && found_starts.all(|start| spots.of_source.contains_key(&start))
        };
        if !is_known(&spots) {
            self.add_spots_by_letters(&mut spots, text);
        }
        tree.set_spots(|name| spots.of_tree.get(&name.start?).copied());
        found.set_spots(|name| spots.of_source.get(&name.start_in(text)?).copied());
        found.leave_out_others(tree, |spot, start| {
            let sign = spots.others.get(&spot);
            sign.is_some_and(|sign| sign.is_at(text, start))
        });
    }

    /// The spots of the signs with the same word behind them that the tree and `text` hold equally often.
    fn spots_by_order(&self, text: &str) -> Spots<'_> {
        let mut equal: HashMap<(char, &str), Equal<'_>> = HashMap::new();
        for sign in &self.signs {
            let key = (sign.mark, word_of(sign.behind));
            equal.entry(key).or_default().0.push(sign);
        }
        for (at, sign) in text.match_indices(SIGNS) {
            let behind = text.get(at + sign.len()..).unwrap_or_default();
            let key = (sign.chars().next().unwrap_or_default(), word_of(behind));
            if let Some((_, places)) = equal.get_mut(&key) {
                places.push(at);
            }
        }
        let mut spots = Spots::default();
        for ((_, word), (signs, places)) in equal {
            let is_same = !word.is_empty() && signs.len() == places.len();
            let pairs = signs.into_iter().zip(places);
            if is_same
                && pairs
                    .clone()
                    .all(|(sign, at)| !sign.is_longer && sign.is_at(text, at))
            {
                pairs.for_each(|pair| spots.add(pair));
            }
        }
        spots
    }

    /// Adds the spots of the other signs by the letters that the tree and `text` share.
    fn add_spots_by_letters<'s>(&'s self, spots: &mut Spots<'s>, text: &str) {
        let kept = text.char_indices().filter(|(_, c)| is_kept(*c));
        let (places, letters): (Vec<usize>, Vec<char>) = kept.unzip();
        let shared = SharedLetters::of(&self.letters, &letters);
        // The spots by the order are smaller.
        let known =
            |(spot, is_shared): (usize, bool)| is_shared.then_some(self.letters.len() + spot);
        for sign in &self.signs {
            if spots.of_tree.contains_key(&sign.at) {
                continue;
            }
            let Some(spot) = known(shared.left_place(sign.at)) else {
                continue;
            };
            match sign.giver {
                Giver::Name => _ = spots.of_tree.insert(sign.at, spot),
                Giver::Other => _ = spots.others.insert(spot, sign),
                Giver::Block => {}
            }
        }
        for (index, (at, c)) in places.into_iter().zip(&letters).enumerate() {
            if SIGNS.contains(c)
                && let Some(spot) = known(shared.right_place(index))
            {
                spots.of_source.entry(at).or_insert(spot);
            }
        }
    }
}

/// The letters that `text` starts with.
fn word_of(text: &str) -> &str {
    text.split(|c: char| !c.is_alphanumeric())
        .next()
        .unwrap_or_default()
}

/// The equal signs of a tree, and the places of those in its source.
type Equal<'t> = (Vec<&'t Sign<'t>>, Vec<usize>);

/// Where the signs of a tree and of its source stand.
#[derive(Default)]
struct Spots<'t> {
    /// Those of the names of the tree by their places in its letters.
    of_tree: HashMap<usize, usize>,
    /// Those of the source by their places in it.
    of_source: HashMap<usize, usize>,
    /// The signs that are none of a name of the tree by their spots.
    others: HashMap<usize, &'t Sign<'t>>,
}

impl<'t> Spots<'t> {
    /// Adds a sign with its place in the source.
    fn add(&mut self, (sign, at): (&'t Sign<'t>, usize)) {
        self.of_source.insert(at, sign.at);
        if sign.giver == Giver::Name {
            self.of_tree.insert(sign.at, sign.at);
        } else {
            self.others.insert(sign.at, sign);
        }
    }
}
