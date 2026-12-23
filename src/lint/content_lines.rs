//! Where the block pass read the lines of a paragraph, heading, caption or term. The source alone does
//! not tell: a `>` of a lazy line is text, and a tab, a `+` or marker attributes move the columns.

use crate::block::events::{Event, LeafKind};
use crate::block::table::Pieces;
use crate::source::Source;
use std::ops::Range;

pub(super) struct ContentLines {
    /// The pieces of each content of several lines, in source order.
    contents: Vec<Pieces>,
    /// C2-B-234: the comments that would, as text, end the label that holds them, in source order.
    label_ends: Vec<usize>,
}

impl ContentLines {
    pub(super) fn new(source: &str) -> Self {
        let blocks = crate::block::scan(&Source::original_text(source));
        let mut contents: Vec<_> = blocks
            .events
            .into_iter()
            .filter_map(|event| match event {
                Event::Leaf {
                    kind:
                        LeafKind::Paragraph { pieces, .. }
                        | LeafKind::Heading { pieces, .. }
                        | LeafKind::Term { pieces }
                        | LeafKind::Caption { pieces },
                    ..
                } if pieces.len() > 1 => Some(pieces),
                _ => None,
            })
            .collect();
        contents.sort_unstable_by_key(|pieces| pieces.first().map(|piece| piece.start));
        Self {
            contents,
            label_ends: blocks.label_ends,
        }
    }

    /// Whether the comment whose percent signs start at `at` would, as text, end its label.
    pub(super) fn ends_label(&self, at: usize) -> bool {
        self.label_ends.binary_search(&at).is_ok()
    }

    /// The lines of the content of several lines that holds `at`.
    pub(super) fn around(&self, at: usize) -> Option<Vec<Range<usize>>> {
        let next = self
            .contents
            .partition_point(|pieces| pieces.first().is_some_and(|piece| piece.start <= at));
        let pieces = self.contents.get(next.checked_sub(1)?)?;
        (at < pieces.last()?.end)
            .then(|| pieces.iter().map(|piece| piece.start..piece.end).collect())
    }
}
