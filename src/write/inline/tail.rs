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
}

impl Tail {
    /// The place that the parser finds behind `node`, whose part is the last `len` bytes of `out`. The backslash that
    /// ends it is still `pending`.
    pub(super) fn behind(
        &mut self,
        w: &mut Writer<'_>,
        node: V<'_>,
        (out, len): (&str, usize),
        pending: Option<&TrailingBackslash>,
    ) -> Option<Place> {
        let is_line_comment = kind(node) == NodeKind::Comment && s(node, "form") != Some("braced");
        let part = out.len().saturating_sub(len);
        let ending = out.get(part..).and_then(|part| part.find('\n'));
        if let Some(ending) = ending.filter(|_| is_line_comment && !w.sources.in_line_block) {
            self.start = part + ending + 1;
            self.left = MOST_READ;
        }
        self.left = self.left.checked_sub(1)?;
        let mut text = out.get(self.start..)?.to_string();
        if let Some(slash) = pending {
            slash.double_in(&mut text);
        }
        // Nothing behind the last node read can end the comment.
        read(w, &text).map(|place| {
            if self.left == 0 {
                place.uncommented()
            } else {
                place
            }
        })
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
