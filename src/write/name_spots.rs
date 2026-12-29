//! C2-W-117: a source that the writer copies, a text or an attribute can give a name that is none of the tree. The letters
//! and the signs of the names that the tree and its source share tell for each name of the source what of the tree gave it.

use super::inline::is_inline_node;
use super::live_text::SharedLetters;
use super::lost_names::{Names, sign_of};
use super::node::{attrs, kind, name_field, s};
use super::written_letters::{all_parts, parts_before, parts_behind};
use crate::view::V;

/// What a mention and a tag start with.
const SIGNS: [char; 2] = ['@', '#'];

fn is_kept(c: char) -> bool {
    c.is_alphanumeric() || SIGNS.contains(&c)
}

fn id_of(node: V<'_>) -> Option<&str> {
    s(attrs(node)?, "id")
}

/// Whether `node`, which is no name, can give one in the source.
pub(super) fn gives_name(node: V<'_>) -> bool {
    let has_sign = || all_parts(node).any(|part| part.contains(SIGNS));
    name_field(node).is_none() && (has_sign() || id_of(node).is_some())
}

/// The letters and signs that the source holds for a tree, in its order.
#[derive(Default)]
pub(super) struct TreeLetters(Vec<char>);

impl TreeLetters {
    pub(super) const fn len(&self) -> usize {
        self.0.len()
    }

    /// Adds those in front of the nodes in `node`. The attributes of a block stand there too.
    pub(super) fn add_before(&mut self, node: V<'_>) {
        if !is_inline_node(kind(node)) {
            self.add_parts_behind(node, false);
        }
        self.0.extend(name_field(node).map(sign_of));
        for part in parts_before(node) {
            self.add(part);
        }
    }

    pub(super) fn add_behind(&mut self, node: V<'_>, is_empty_pair: bool) {
        if is_inline_node(kind(node)) {
            self.add_parts_behind(node, is_empty_pair);
        }
    }

    fn add_parts_behind(&mut self, node: V<'_>, is_empty_pair: bool) {
        let id = id_of(node);
        for part in parts_behind(node, || is_empty_pair) {
            if Some(part) == id {
                self.0.push('#');
            }
            self.add(part);
        }
    }

    fn add(&mut self, part: &str) {
        self.0.extend(part.chars().filter(|c| is_kept(*c)));
    }

    /// Gives each name of the tree and of its source `text` its spot, where it is known, and takes out those of the source
    /// that something else gave.
    pub(super) fn align(&self, tree: &mut Names<'_>, (found, text): (&mut Names<'_>, &str)) {
        let kept = text.char_indices().filter(|(_, c)| is_kept(*c));
        let (places, letters): (Vec<usize>, Vec<char>) = kept.unzip();
        let shared = SharedLetters::of(&self.0, &letters);
        let known = |(spot, is_shared): (usize, bool)| is_shared.then_some(spot);
        tree.set_spots(|name| known(shared.left_place(name.start?)));
        found.set_spots(|name| {
            let start = name.start_in(text)?;
            known(shared.right_place(places.partition_point(|place| *place < start)))
        });
        found.leave_out_others(tree);
    }
}
