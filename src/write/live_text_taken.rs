//! C2-I-024: a written line comment takes in what stands behind it on its line, so the source gives none of it.

use super::Place;
use super::losses::{Host, Losses};
use crate::ast::NodeKind;
use crate::view::V;
use crate::write::inline::{is_inline_node, is_line_comment};
use crate::write::node::{kind, text};

/// What a line comment takes of a node.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Taken {
    Nothing,
    /// The first bytes of a text, up to the end of the line.
    Start(usize),
    All,
}

/// Whether `node` is a line comment that takes in what stands behind it: its value is lost then, or the node where it
/// reads back as a block.
pub(super) fn takes_text(node: V<'_>, losses: &Losses) -> bool {
    is_line_comment(node) && (losses.has_field(node, "value") || losses.has(node))
}

/// What the line comments of a tree take. It reads the nodes in document order.
#[derive(Default)]
pub(super) struct TakenLines {
    slot: Option<usize>,
    /// Whether a line comment is open on the line.
    is_open: bool,
    /// Whether the node before was a hard break of a cell behind an open comment.
    is_at_break: bool,
}

impl TakenLines {
    pub(super) fn read(&mut self, place: &Place<'_>, losses: &Losses) -> Taken {
        let node = place.node;
        let in_cell = place.host == Host::Cell;
        let is_text = kind(node) == NodeKind::Text;
        let is_lost =
            place.is_reported || losses.has(node) || (is_text && losses.has_field(node, "value"));
        self.pass_line_end(place, is_lost);
        let is_behind = self.is_open;
        self.is_open |= takes_text(node, losses);
        // What reads back after all has no report: a construct before the comment took its percent signs.
        if !is_behind || !is_lost {
            return Taken::Nothing;
        }
        match text(node).find('\n').filter(|_| is_text && !in_cell) {
            Some(end) => {
                self.is_open = false;
                Taken::Start(end)
            }
            None => Taken::All,
        }
    }

    /// Closes the comment where its line ends in front of `place` or at it.
    fn pass_line_end(&mut self, place: &Place<'_>, is_lost: bool) {
        let node = place.node;
        let in_cell = place.host == Host::Cell;
        let is_block = place.host == Host::Block && !is_inline_node(kind(node));
        let is_new_slot = place.slot.is_some() && place.slot != self.slot;
        self.slot = place.slot.or(self.slot);
        // C2-W-059: a row can join over a hard break behind a comment. Then the comment takes the next node too.
        let ends_row = self.is_at_break && (!is_lost || loses_by_itself(node));
        self.is_open &= !(is_block || is_new_slot || ends_row);
        self.is_at_break = in_cell && self.is_open && kind(node) == NodeKind::HardBreak;
        // A soft break of a cell is written as a space.
        let is_break = matches!(kind(node), NodeKind::SoftBreak | NodeKind::HardBreak);
        self.is_open &= in_cell || !is_break;
    }
}

/// Whether a report of `node` can have another reason than a comment: a line feed or a blank at an end.
fn loses_by_itself(node: V<'_>) -> bool {
    let value = text(node);
    kind(node) == NodeKind::Text && (value.contains('\n') || value.trim() != value)
}
