//! C2-W-117: the edges that the report of joined texts reads are those of the spelling a group ends with.

use super::grammar::LINE_COMMENT;
use super::repair::{SavedGroup, group_node_ids};
use super::state::Writer;
use super::{blocks, reset_lines};
use crate::view::Arr;

/// Writes the settled `group` again and takes the edges of that write where it gives the same lines. The rounds
/// before it leave the edges of spellings they rejected. Only a line comment makes an edge depend on the spelling.
pub(super) fn record<'t>(w: &mut Writer<'t>, group: Arr<'t>) {
    let has_comment = |w: &Writer<'_>| w.lines.iter().any(|line| line.contains(LINE_COMMENT));
    if w.boundaries.is_none() || !w.settlement.repaired || !has_comment(w) {
        return;
    }
    // The write can drop losses of the group (`place::settle`), so it gets a list of its own.
    let losses = std::mem::take(&mut w.sp.losses);
    let settled = SavedGroup::new(w, group);
    let lines = std::mem::take(&mut w.lines);
    let earlier = w.boundaries.replace(Box::default());
    reset_lines(w);
    blocks::write_blocks(w, group, "", 0, false);
    let is_same = w.lines == lines;
    let selected = std::mem::replace(&mut w.boundaries, earlier);
    let nodes = group_node_ids(w, group);
    if is_same && let (Some(edges), Some(selected)) = (&mut w.boundaries, selected) {
        edges.replace_below(&nodes, *selected);
    }
    settled.restore(w, 0, group);
    w.sp.losses = losses;
}
