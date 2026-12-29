//! C2-W-117: a source that the writer copies, a text or an attribute can give a name that is none of the tree. The letters
//! that the tree and its source share tell for each name of the source what of the tree gave it.

use super::inline::is_inline_node;
use super::live_text::SharedLetters;
use super::lost_names::Names;
use super::node::{kind, name_field};
use super::written_letters::{Parts, all_parts, parts_before, parts_behind};
use crate::view::V;
use std::ops::Range;

/// What a mention and a tag start with.
const SIGILS: [char; 2] = ['@', '#'];

/// Whether `node`, which is no name, can give one in the source.
pub(super) fn gives_name(node: V<'_>) -> bool {
    name_field(node).is_none() && all_parts(node).any(|part| part.contains(SIGILS))
}

/// The letters that the source holds for a tree, in its order.
#[derive(Default)]
pub(super) struct TreeLetters {
    letters: Vec<char>,
    /// Those of the parts beside the names that can give one, in order.
    given: Vec<Range<usize>>,
}

impl TreeLetters {
    pub(super) const fn len(&self) -> usize {
        self.letters.len()
    }

    /// Adds the letters in front of the nodes in `node`. The attributes of a block stand there too.
    pub(super) fn add_before(&mut self, node: V<'_>) {
        if !is_inline_node(kind(node)) {
            self.add(&parts_behind(node, || false), true);
        }
        self.add(&parts_before(node), name_field(node).is_none());
    }

    pub(super) fn add_behind(&mut self, node: V<'_>, is_empty_pair: bool) {
        if is_inline_node(kind(node)) {
            self.add(&parts_behind(node, || is_empty_pair), true);
        }
    }

    fn add(&mut self, parts: &Parts<'_>, can_give: bool) {
        for part in parts {
            let start = self.letters.len();
            let letters = part.chars().filter(|c| c.is_alphanumeric());
            self.letters.extend(letters);
            if can_give && part.contains(SIGILS) {
                self.given.push(start..self.letters.len());
            }
        }
    }

    /// Gives each name of the tree and of its source `text` its spot, where it is known, and takes out those of the source
    /// that another node gave.
    pub(super) fn align(&self, tree: &mut Names<'_>, (found, text): (&mut Names<'_>, &str)) {
        let is_letter = |(_, c): &(usize, char)| c.is_alphanumeric();
        let (places, letters): (Vec<usize>, Vec<char>) =
            text.char_indices().filter(is_letter).unzip();
        let shared = SharedLetters::of(&self.letters, &letters);
        let known = |(spot, is_shared): (usize, bool)| is_shared.then_some(spot);
        tree.set_spots(|name| known(shared.left_place(name.start?)));
        found.set_spots(|name| {
            let start = name.start_in(text)?;
            known(shared.right_place(places.partition_point(|place| *place < start)))
        });
        let spot_of = |at: usize| shared.left_place(at).0;
        let given = self.given.iter();
        let given: Vec<_> = given
            .map(|range| spot_of(range.start)..spot_of(range.end))
            .collect();
        found.leave_out(|spot| {
            let next = given.partition_point(|range| range.end <= spot);
            given.get(next).is_some_and(|range| range.contains(&spot))
        });
    }
}
