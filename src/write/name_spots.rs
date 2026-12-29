//! C2-W-117: a source that the writer copies, or a text, can give a name that is none of the tree. The letters that the tree
//! and its source share tell for each name of the source what of the tree gave it.

use super::live_text::SharedLetters;
use super::lost_names::Names;
use super::node::{has, kind, s};
use super::written_letters::{add_letters_before, add_letters_behind};
use crate::ast::NodeKind;
use crate::view::V;
use std::ops::Range;

/// What a mention and a tag start with.
const SIGILS: [char; 2] = ['@', '#'];

/// Whether `node`, which is no name, can give one in the source.
pub(super) fn gives_name(node: V<'_>) -> bool {
    let shown = match kind(node) {
        NodeKind::Text => s(node, "value"),
        NodeKind::CitationGroup => s(node, "raw"),
        NodeKind::InlineExtension if has(node, "source") => {
            node.get("source").and_then(|source| s(source, "body"))
        }
        _ => None,
    };
    shown.is_some_and(|shown| shown.contains(SIGILS))
}

/// The letters that the source holds for a tree, as [`Names`] counts them.
#[derive(Default)]
pub(super) struct TreeLetters {
    letters: Vec<char>,
    /// Those of the nodes that can give a name, in order.
    given: Vec<Range<usize>>,
}

impl TreeLetters {
    pub(super) fn add_before(&mut self, node: V<'_>) {
        let start = self.letters.len();
        add_letters_before(node, &mut self.letters);
        if gives_name(node) {
            self.given.push(start..self.letters.len());
        }
    }

    pub(super) fn add_behind(&mut self, node: V<'_>, is_empty_pair: bool) {
        add_letters_behind(node, is_empty_pair, &mut self.letters);
    }

    /// Gives each name of the tree and of its source `text` its spot, where it is known, and takes out those of the source
    /// that another node gave.
    pub(super) fn align(&self, tree: &mut Names<'_>, (found, text): (&mut Names<'_>, &str)) {
        let is_letter = |(_, c): &(usize, char)| c.is_alphanumeric();
        let (places, letters): (Vec<usize>, Vec<char>) =
            text.char_indices().filter(is_letter).unzip();
        let shared = SharedLetters::of(&self.letters, &letters);
        let known = |(spot, is_shared): (usize, bool)| is_shared.then_some(spot);
        tree.set_spots(|name| known(shared.left_place(name.place)));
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
