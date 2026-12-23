//! C2-I-023: a line comment holds no line ending, so what its value has behind one is read as content (C2-W-006). Only
//! the parser tells where the line ends up, with the nodes behind the comment on it.

use super::place::Place;
use super::{NodeKind, V, Writer, children, kind, s};
use crate::write::check::Chunk;

/// How many nodes behind the comment are read, so that a long line costs no quadratic work.
const MOST_READ: usize = 8;

/// The text behind the first line ending of the last line comment of an inline list.
#[derive(Default)]
pub(super) struct Tail {
    text: String,
    left: usize,
}

impl Tail {
    /// The place behind `node`, which was written as `part`: the one that the parser finds, or else `place`.
    pub(super) fn behind(
        &mut self,
        w: &mut Writer<'_>,
        node: V<'_>,
        part: &str,
        place: Place,
    ) -> Place {
        let is_line_comment = kind(node) == NodeKind::Comment && s(node, "form") != Some("braced");
        if let Some((_, rest)) = part.split_once('\n').filter(|_| is_line_comment) {
            self.text = rest.to_string();
            self.left = if w.sources.in_line_block {
                0
            } else {
                MOST_READ
            };
        } else if self.left > 0 {
            self.text.push_str(part);
        }
        if self.left == 0 {
            return place;
        }
        self.left -= 1;
        self.read(w).unwrap_or(place)
    }

    fn read(&self, w: &mut Writer<'_>) -> Option<Place> {
        let chunk = Chunk::new(format!("x\n{}:a[b]\n", self.text));
        let last = children(chunk.parse(w)).last();
        let last = children(last.filter(|block| kind(*block) == NodeKind::Paragraph)?).last()?;
        Some(match kind(last) {
            NodeKind::InlineExtension => Place::OPEN,
            NodeKind::Comment => Place::IN_COMMENT,
            _ => Place::CLOSED,
        })
    }
}
