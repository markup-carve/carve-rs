//! C2-W-016, C2-W-088, C2-W-117: the line ends that a text holds. The parse reads them as soft breaks or drops them.

use super::super::inline::IN_CELL;
use super::super::node::{N, children, id, is_break, text};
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
        owner,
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
    owner: N<'t>,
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
        (self.is_last() && behind.is_empty()).then_some(behind)
    }

    /// The soft break behind the CR stays to be read. `terminal_cr_loss` takes a CR at the end that no wrapper holds.
    fn behind_dropped_cr(&self, e: N<'_>) -> Option<&'n str> {
        let line = self.behind_cr();
        if !line.is_empty() || !self.rest.contains('\r') {
            return None;
        }
        let is_held = || children(self.owner).last().map(id) != Some(id(e));
        let is_dropped =
            self.is_last() && is_held() || self.is_read_as_break() && is_break(self.next);
        is_dropped.then_some(line)
    }
}
