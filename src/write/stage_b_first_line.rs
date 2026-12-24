//! C2-W-099: the blank line above a first line that reads as something else.

use super::super::{GroupReads, group_source, reads_as};
use super::{StageB, may_parse};
use crate::ast::NodeKind;
use crate::write::node::{children, kind};

impl StageB<'_, '_, '_> {
    /// Check the bare spelling in its required document context before
    /// drawing any conclusions from the first line (C2-W-099).
    pub(super) fn set_first_line_context(&mut self) {
        if self.first
            && self.w.lines.first().is_some_and(|line| {
                line.starts_with('\u{feff}')
                    || (crate::block::shapes::frontmatter_closer(line)
                        && self.group.first().is_some_and(|node| {
                            kind(node) == NodeKind::Paragraph
                                && children(node)
                                    .first()
                                    .is_some_and(|first| kind(first) == NodeKind::SmartPunctuation)
                        }))
            })
        {
            self.w.settlement.repaired = true;
            self.w.blank_first = true;
            self.first = false;
            self.context_blank = true;
        }
    }

    /// C2-W-099: the blank first line stays only where line 1 of the repaired group still reads as something else.
    pub(super) fn drop_context_blank(&mut self) {
        let opens = |line: &String| {
            line.starts_with('\u{feff}') || crate::block::shapes::frontmatter_closer(line)
        };
        if !(self.context_blank && self.w.blank_first)
            || self.w.lines.first().is_none_or(opens)
            || !may_parse(self.w, self.group, true)
        {
            return;
        }
        let reads = GroupReads {
            kept: self.round.chunks,
            reads: self.round.reads,
        };
        let source = group_source(self.w, true);
        if reads.read(self.w, source, |w, parsed| reads_as(w, self.group, parsed)) {
            self.w.blank_first = false;
        }
    }
}
