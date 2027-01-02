//! C2-W-016, C2-W-088, C2-W-117: the line ends that a text holds and the soft breaks at the end of a block. The parse
//! reads them as soft breaks or drops them.

use super::super::inline::{IN_CELL, is_blank_text};
use super::super::node::{N, attrs, children, id, is_break, text};
use super::compare::is_leaf_block;
use super::{Check, Cursor, RepairProcedure};
use crate::ast::NodeKind;
use crate::view::{Arr, V};
use crate::write::node::kind;

const BLANKS: [char; 2] = [' ', '\t'];

/// Steps over a line end at the cursor in the text `e`: a line feed reads back as a soft break, or as nothing at the end
/// of its block, and a CR that ends its line as nothing. The value is lost, and the comparison goes on behind it.
pub(super) fn step_over_line_end<'t>(
    c: &mut Check<'t>,
    (e, es): (N<'t>, &[N<'t>]),
    as_: Arr<'_>,
    at: &mut Cursor,
    owner: N<'t>,
) -> bool {
    if c.procedure != RepairProcedure::StageB || c.flags & IN_CELL != 0 || c.cut || at.aj > 0 {
        return false;
    }
    let line = Line {
        rest: text(e).get(at.vi..).unwrap_or_default(),
        next: es.get(at.i + 1).copied(),
        read: as_.get(at.j),
        is_first: at.i == 0 && at.j == 0,
        owner,
        ends_group: c.group_end == Some(id(e)),
    };
    let Some(behind) = line.behind_feed().or_else(|| line.behind_dropped_cr(e)) else {
        return false;
    };
    if line.is_read_as_break() && line.has_feed() {
        at.j += 1;
    }
    c.unread.push((e, Some(at.vi)));
    at.vi = text(e).len() - behind.len();
    if behind.is_empty() {
        at.i += 1;
        at.vi = 0;
    }
    true
}

/// The rest of a text from the cursor on, and what stands behind it in the tree and in the parse.
struct Line<'n, 't, 'a> {
    rest: &'n str,
    next: Option<N<'t>>,
    read: Option<V<'a>>,
    /// Whether nothing of the block is read yet.
    is_first: bool,
    owner: N<'t>,
    /// Whether the text is the last one of the group.
    ends_group: bool,
}

impl<'n> Line<'n, '_, '_> {
    /// The rest behind its first blanks and one CR, which belongs to the line end.
    fn behind_cr(&self) -> &'n str {
        let line = self.rest.trim_start_matches(BLANKS);
        line.strip_prefix('\r').unwrap_or(line)
    }

    fn has_feed(&self) -> bool {
        self.behind_cr().starts_with('\n')
    }

    fn is_read_as_break(&self) -> bool {
        (self.read).is_some_and(|read| kind(read) == NodeKind::SoftBreak)
    }

    /// Whether the text ends its block. A line of a line block keeps its line ends.
    fn is_last(&self) -> bool {
        let is_leaf = is_leaf_block(self.owner) && kind(self.owner) != NodeKind::Line;
        is_leaf && self.read.is_none() && self.next.is_none()
    }

    fn behind_feed(&self) -> Option<&'n str> {
        let behind = self.behind_cr().strip_prefix('\n')?;
        if self.is_read_as_break() && kind(self.owner) != NodeKind::Line {
            return Some(behind.trim_start_matches(BLANKS));
        }
        let is_dropped = self.is_first && self.next.is_some() && kind(self.owner) != NodeKind::Line
            || self.is_last() && behind.is_empty();
        is_dropped.then_some(behind)
    }

    /// The soft break behind the CR stays to be read. A CR stepped over is `unread`, so `report_line_ends` names it. Only the
    /// one at the end of the group that no wrapper holds is left to `terminal_cr_loss`.
    fn behind_dropped_cr(&self, e: N<'_>) -> Option<&'n str> {
        let line = self.behind_cr();
        if !line.is_empty() || !self.rest.contains('\r') {
            return None;
        }
        let is_held = || children(self.owner).last().map(id) != Some(id(e));
        let is_dropped = self.is_last() && (!self.ends_group || is_held())
            || self.is_read_as_break() && is_break(self.next);
        is_dropped.then_some(line)
    }
}

/// C2-W-088, C2-W-124: `nodes` without the soft breaks or the empty text at the end of the leaf block `e`, which write
/// nothing. A line of a line block and a cell have rules of their own for them, and a lost wrapper stands for its texts.
pub(super) fn lose_end_breaks<'n, 't>(
    c: &mut Check<'t>,
    e: N<'t>,
    nodes: &'n [N<'t>],
) -> &'n [N<'t>] {
    let is_leaf = matches!(
        kind(e),
        NodeKind::Paragraph | NodeKind::Heading | NodeKind::DefinitionTerm
    );
    if !is_leaf || c.procedure != RepairProcedure::StageB {
        return nodes;
    }
    let is_own = || nodes.last().map(|n| id(*n)) == children(e).last().map(id);
    if let Some((kept, lost)) = end_empty_text(nodes).filter(|_| is_own()) {
        c.unread.push((lost, None));
        return kept;
    }
    let end = end_breaks(nodes);
    let (kept, lost) = nodes.split_at(end);
    lose_unwritten_end(c, lost);
    kept
}

/// C2-A-161, C2-W-117: `nodes` up to the empty texts at their end, which are one text, and the first of those. Beside
/// another text, or a no-break space that is written as one, they are a part of it; the reports of a break and a comment
/// stand for them.
fn end_empty_text<'n, 't>(nodes: &'n [N<'t>]) -> Option<(&'n [N<'t>], N<'t>)> {
    let is_empty = |node: &N<'_>| {
        kind(*node) == NodeKind::Text && text(*node).is_empty() && attrs(*node).is_none()
    };
    let last = nodes.iter().rposition(|node| !is_empty(node))?;
    let (kept, lost) = nodes.split_at(last + 1);
    let joins = matches!(
        kind(*kept.last()?),
        NodeKind::Text
            | NodeKind::NonBreakingSpace
            | NodeKind::SoftBreak
            | NodeKind::HardBreak
            | NodeKind::Comment
    );
    (!joins).then_some((kept, *lost.first()?))
}

/// The count of `nodes` up to the soft breaks at their end, past texts of blanks.
fn end_breaks(nodes: &[N<'_>]) -> usize {
    let is_break = |node: &N<'_>| kind(*node) == NodeKind::SoftBreak;
    let content = (nodes.iter()).rposition(|node| !is_break(node) && !is_blank_text(*node));
    let behind = content.map_or(0, |at| at + 1);
    let end = nodes.iter().skip(behind).position(is_break);
    end.map_or(nodes.len(), |at| behind + at)
}

/// C2-W-151: of the soft breaks and texts of blanks `lost` at the end of a block, only the blanks are no loss. An empty
/// text is a node that does not read back.
pub(super) fn lose_unwritten_end<'t>(c: &mut Check<'t>, lost: &[N<'t>]) {
    let is_lost = |node: &&N<'t>| kind(**node) == NodeKind::SoftBreak || text(**node).is_empty();
    c.unread
        .extend(lost.iter().filter(is_lost).map(|node| (*node, None)));
}
