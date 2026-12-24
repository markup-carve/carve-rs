//! C2-W-125 row one: the literal braces in the content of a missing node, which a kind rescue escapes one per round
//! from the last to the first.

use super::super::node::{N, id, text};
use super::super::state::Writer;
use super::escape::{last_text, takes_backslash};
use super::{closing_mark, texts_below};
use crate::write::grammar::{self, byte, ch};
use crate::write::node::kind;

/// The braces of `owner` its repair row searches.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum BraceRow {
    /// Every brace of the content.
    Content,
    /// The braces of the last text that read as a braced opener.
    Opening,
}

/// The row that placed one escape, so the braces the next rounds ask for can be read off it.
#[derive(Clone, Copy)]
pub struct BraceStream<'t> {
    owner: N<'t>,
    row: BraceRow,
}

/// What a brace of a stream could open: the stream and the byte behind the brace.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct BraceSort {
    owner: usize,
    row: BraceRow,
    behind: Option<u8>,
}

impl<'t> BraceStream<'t> {
    pub(super) const fn new(owner: N<'t>, row: BraceRow) -> Self {
        Self { owner, row }
    }

    pub fn continues(&self, earlier: &Self) -> bool {
        id(self.owner) == id(earlier.owner) && self.row == earlier.row
    }

    pub fn sort(&self, node: N<'_>, at: usize) -> BraceSort {
        BraceSort {
            owner: id(self.owner),
            row: self.row,
            behind: text(node).as_bytes().get(at + 1).copied(),
        }
    }

    /// The bare braces of the stream, the last one first.
    pub fn braces<'w>(
        self,
        w: &'w Writer<'t>,
    ) -> impl Iterator<Item = (N<'t>, usize)> + use<'w, 't> {
        let texts = match self.row {
            BraceRow::Content => texts_below(self.owner),
            BraceRow::Opening => last_text(Some(self.owner)).into_iter().collect(),
        };
        texts.into_iter().rev().flat_map(move |node| {
            let held = w.escapes_of(node);
            let offsets = text(node).rmatch_indices(ch::LBRACE);
            offsets
                .map(move |(at, _)| (node, at))
                .filter(move |&(node, at)| {
                    self.takes(node, at)
                        && held.binary_search(&at).is_err()
                        && takes_backslash(w, node, at)
                })
        })
    }

    fn takes(self, node: N<'_>, at: usize) -> bool {
        self.row == BraceRow::Content || opens_braced(self.owner, node, at)
    }
}

/// Whether the byte at `at` of the last text of `owner` is a brace that a braced mark follows, or the closing mark of
/// `owner` at the end of the text.
pub(super) fn opens_braced(owner: N<'_>, last: N<'_>, at: usize) -> bool {
    let value = text(last).as_bytes();
    value.get(at) == Some(&byte::LBRACE)
        && value
            .get(at + 1)
            .copied()
            .or(closing_mark(kind(owner)))
            .is_some_and(grammar::is_braced_mark)
}
