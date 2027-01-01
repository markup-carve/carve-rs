//! A caption that no authored block above it can repair.

use super::super::authored_titles::may_miss_line_ends;
use super::super::compare::different_children;
use super::super::node::{self, children, id};
use super::super::state::Writer;
use super::super::{GroupReads, group_source};
use crate::view::Arr;
use crate::write::grammar::byte;

/// The leaf block that a caption of a one-block group holds.
pub(super) fn caption_leaf(group: Arr<'_>) -> Option<usize> {
    let caption = node::caption(group.single()?)?;
    children(caption).single().map(id)
}

/// Whether the kept parse of the group as written holds another caption than the group. A caption starts at the only line
/// of the group that starts with `^` and reads nothing above it, so the same lines give the same caption below any other
/// spelling of the block.
pub(super) fn misreads_caption(
    w: &Writer<'_>,
    (group, first): (Arr<'_>, bool),
    cache: GroupReads<'_>,
) -> bool {
    let is_opener = |line: &&String| line.as_bytes().first() == Some(&byte::CARET);
    if may_miss_line_ends(w) || w.lines.iter().filter(is_opener).count() != 1 {
        return false;
    }
    let read = || {
        let (_, parsed) = cache.reads.get(w, &group_source(w, first))?;
        node::caption(children(parsed).single()?)
    };
    group
        .single()
        .and_then(node::caption)
        .zip(read())
        .is_some_and(|(caption, read)| different_children(caption, read))
}
