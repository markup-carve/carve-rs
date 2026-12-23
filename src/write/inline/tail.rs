//! C2-I-023: a line comment holds no line ending, so what its value has behind one is read as content (C2-W-006). Only
//! the parser tells where the line ends up, with the nodes behind the comment on it.

use super::backslash::TrailingBackslash;
use super::place::Place;
use super::{NodeKind, V, Writer, children, kind, s};
use crate::write::check::Chunk;

/// How many nodes behind the comment are read, so that a long line costs no quadratic work.
const MOST_READ: usize = 8;

/// Where the text behind the first line ending of the last line comment starts in the output of an inline list.
#[derive(Default)]
pub(super) struct Tail {
    start: usize,
    left: usize,
    /// Whether a node opened a comment on its own, whatever stands behind it.
    in_comment: bool,
    /// Whether the last node read stood in a comment.
    was_in_comment: bool,
}

impl Tail {
    /// The place that the parser finds behind `node`, whose part is the last `len` bytes of `out`. The backslash that
    /// ends it is still `pending`, and `place` is the place that the part alone gives.
    pub(super) fn behind(
        &mut self,
        w: &mut Writer<'_>,
        node: V<'_>,
        (out, len): (&str, usize),
        pending: Option<&TrailingBackslash>,
        place: Place,
    ) -> Place {
        let is_line_comment = kind(node) == NodeKind::Comment && s(node, "form") != Some("braced");
        if self.left == 0 && !is_line_comment {
            return place;
        }
        let part = out.len().saturating_sub(len);
        let ending = out.get(part..).and_then(|part| part.find('\n'));
        if let Some(ending) = ending.filter(|_| is_line_comment && !w.sources.in_line_block) {
            self.start = part + ending + 1;
            self.left = MOST_READ;
            self.in_comment = false;
            self.was_in_comment = false;
        }
        if self.left == 0 {
            return place;
        }
        self.left -= 1;
        self.in_comment |= place.in_comment && (is_line_comment || !self.was_in_comment);
        let mut text = out.get(self.start..).unwrap_or("").to_string();
        if let Some(slash) = pending {
            slash.double_in(&mut text);
        }
        let place = read(w, &text).unwrap_or(place);
        // Behind the last node read nothing tells that a later code span takes in the opener of the comment.
        self.was_in_comment = place.in_comment;
        if place.in_comment && self.left == 0 && !self.in_comment {
            return out.chars().next_back().map_or(Place::OPEN, Place::after);
        }
        place
    }
}

fn read(w: &mut Writer<'_>, text: &str) -> Option<Place> {
    let chunk = Chunk::new(format!("x\n{text}:a[b]\n"));
    let last = children(chunk.parse(w)).last();
    let last = children(last.filter(|block| kind(*block) == NodeKind::Paragraph)?).last()?;
    Some(match kind(last) {
        NodeKind::InlineExtension => Place::OPEN,
        NodeKind::Comment => Place::IN_COMMENT,
        _ => Place::CLOSED,
    })
}
