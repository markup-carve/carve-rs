//! C2-W-088: the bare comparison covers the whole group. Behind a tree paragraph whose parse ended early, as a line
//! of it opened another block, the comparison goes on from the next line that a parsed paragraph reads too.

use super::super::node::{N, children, is_break, pos_field};
use super::super::state::Writer;
use super::across::interrupts_paragraph;
use super::opened_line::{repair_content_line, repair_opened_line};
use super::{
    Check, RepairProcedure, compare::attribute_line, compare::is_leaf_block, compare_inlines,
    escape_line_start, is_escaped, refs, written_newlines,
};
use crate::ast::NodeKind;
use crate::view::{Arr, V};
use crate::write::node::kind;

/// Behind tree block `e`, whose parse `as_[from]` read its first line as another block.
pub(super) fn resume_leaf_line<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    e: N<'t>,
    as_: Arr<'_>,
    from: usize,
) {
    let Some(base) = as_.get(from).and_then(|a| pos_field(a, "startLine")) else {
        return;
    };
    resume_lines(w, c, e, base, base + 1, as_.from(from));
}

/// Behind tree paragraph `e`, whose parsed paragraph `as_[at]` ended on an earlier line, as a block opener
/// interrupted it. The losses of `c` from `losses` on are those of `e`.
pub(super) fn resume_ended_leaf<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    e: N<'t>,
    (as_, at): (Arr<'_>, usize),
    losses: usize,
) {
    super::split_text::lose_behind(w, c, e, as_.from(at + 1), losses);
    let Some(a) = as_.get(at) else { return };
    if kind(a) != NodeKind::Paragraph || at + 1 >= as_.len() {
        return;
    }
    let (Some(start), Some(end)) = (pos_field(a, "startLine"), pos_field(a, "endLine")) else {
        return;
    };
    // Only a parse with fewer lines than the tree paragraph's breaks ended early; others need no walk. The breaks
    // alone, as carve-js counts them: the line endings inside a code span or image alt do not count.
    let breaks = children(e).iter().filter(|n| is_break(Some(*n))).count();
    if i64::try_from(breaks).unwrap_or(i64::MAX) <= end - start {
        return;
    }
    resume_lines(w, c, e, start, end + 1, as_.from(at + 1));
}

/// Compares the inlines of paragraph `e` from its first line at or below `min` that a paragraph of `roots` reads
/// too. A line of `e` where `roots` opens another block reports its opener first (C2-W-092).
fn resume_lines<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    e: N<'t>,
    base: i64,
    min: i64,
    roots: Arr<'_>,
) {
    if c.procedure != RepairProcedure::StageB || kind(e) != NodeKind::Paragraph {
        return;
    }
    // A handle of its own: the comparison below resyncs on `c.source` too.
    let source = c.source.clone().unwrap_or_default();
    let mut lines = LineStarts::new(roots, &source);
    let nodes = refs(children(e));
    let flags = c.flags;
    let mut line = base;
    for (k, &node) in nodes.iter().enumerate() {
        line += i64::try_from(written_newlines(w, flags, node)).unwrap_or(0);
        if !is_break(Some(node)) || line < min || k + 1 == nodes.len() {
            continue;
        }
        let rest = nodes.get(k + 1..).unwrap_or_default();
        match lines.at(line) {
            // C2-W-092: a line of a line block opened above has no opener of its own; it is one where it would
            // interrupt `e`.
            Line::OfLineBlock if !interrupts_paragraph(w, c, &nodes, k + 1) => {}
            Line::Opener | Line::OfLineBlock => {
                escape_opened_line(w, c, &nodes, k + 1, e);
                repair_opened_line(w, c, rest, e, lines.opened, None);
            }
            Line::Content => repair_content_line(w, c, &nodes, k + 1, e),
            Line::Inlines(found) => {
                compare_inlines(w, c, rest, found, e);
                break;
            }
            Line::Other => {}
        }
    }
}

/// The line at `nodes[from]` opened a block in the parse; its opener takes the escape unless it holds one.
fn escape_opened_line<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    nodes: &[N<'t>],
    from: usize,
    owner: N<'t>,
) {
    let Some(&first) = nodes.get(from) else {
        return;
    };
    if kind(first) == NodeKind::Text && !is_escaped(w, c, first, 0) {
        escape_line_start(w, c, nodes, from, owner);
    }
}

/// What the parse holds at the start of a line.
enum Line<'a> {
    /// The inlines of a paragraph from the start of the line on.
    Inlines(Arr<'a>),
    /// Another block starts on the line.
    Opener,
    /// A line of a line block starts on the line.
    OfLineBlock,
    /// A block has its own opener on the line, below attribute lines.
    Content,
    Other,
}

/// What the parsed blocks hold at the start of each line, asked for in growing line order with one forward pass.
struct LineStarts<'a, 's> {
    /// The blocks still to visit, in reverse document order; leaf blocks are not entered.
    pending: Vec<V<'a>>,
    block: Option<V<'a>>,
    child: usize,
    /// The block that opened at the line last asked for.
    opened: Option<V<'a>>,
    /// The line below its attribute lines where the block that last opened has its own opener, or 0.
    opener_below: i64,
    /// The written source the blocks were parsed from.
    source: &'s str,
}

impl<'a, 's> LineStarts<'a, 's> {
    fn new(roots: Arr<'a>, source: &'s str) -> Self {
        let mut pending: Vec<V<'a>> = roots.iter().collect();
        pending.reverse();
        let block = pending.pop();
        let mut lines = Self {
            pending,
            block,
            child: 0,
            opened: None,
            opener_below: 0,
            source,
        };
        lines.enter();
        lines
    }

    fn at(&mut self, line: i64) -> Line<'a> {
        if line == self.opener_below {
            return Line::Content;
        }
        let mut block = self.block;
        while let Some(b) = block {
            let (Some(start), end) = (pos_field(b, "startLine"), pos_field(b, "endLine")) else {
                return Line::Other;
            };
            if start > line {
                return Line::Other;
            }
            if start == line {
                return self.starting(b);
            }
            if kind(b) == NodeKind::Paragraph && end.is_some_and(|end| end >= line) {
                return self.continuing(children(b), line);
            }
            if self.opener_line(b) == line {
                self.next();
                return Line::Content;
            }
            block = self.next();
        }
        Line::Other
    }

    fn next(&mut self) -> Option<V<'a>> {
        self.block = self.pending.pop();
        self.child = 0;
        self.enter();
        self.block
    }

    fn enter(&mut self) {
        if let Some(block) = self.block.filter(|b| !is_leaf_block(*b)) {
            self.pending.extend(children(block).iter().rev());
        }
    }

    fn starting(&mut self, block: V<'a>) -> Line<'a> {
        if kind(block) == NodeKind::Paragraph {
            return Line::Inlines(children(block));
        }
        self.opener_below = self.opener_line(block);
        self.opened = Some(block);
        self.next();
        if kind(block) == NodeKind::Line {
            Line::OfLineBlock
        } else {
            Line::Opener
        }
    }

    /// The line below attribute lines where `block` has its own opener, or 0: the first of its lines in the source
    /// that is no attribute line. A container whose first child starts on that line leaves it to the walk into it.
    fn opener_line(&self, block: V<'_>) -> i64 {
        let (Some(start), Some(end)) = (pos_field(block, "startLine"), pos_field(block, "endLine"))
        else {
            return 0;
        };
        if kind(block) == NodeKind::Paragraph {
            return 0;
        }
        let column = pos_field(block, "startColumn")
            .and_then(|c| usize::try_from(c - 1).ok())
            .unwrap_or(0);
        let mut lines = self
            .source
            .lines()
            .skip(usize::try_from(start - 1).unwrap_or(0));
        let mut line = start;
        while line < end {
            let text = lines.next().and_then(|l| l.get(column..)).unwrap_or("");
            if !attribute_line(text.trim_end_matches([' ', '\t'])) {
                break;
            }
            line += 1;
        }
        let first_child = children(block)
            .first()
            .and_then(|n| pos_field(n, "startLine"));
        if line == start || (!is_leaf_block(block) && first_child == Some(line)) {
            0
        } else {
            line
        }
    }

    /// The inlines of a paragraph that continues on `line`, from its start on.
    fn continuing(&mut self, kids: Arr<'a>, line: i64) -> Line<'a> {
        while self.child + 1 < kids.len() {
            let next = kids
                .get(self.child + 1)
                .and_then(|n| pos_field(n, "startLine"));
            if next.is_some_and(|next| next > line) {
                return Line::Other;
            }
            if is_break(kids.get(self.child)) && next == Some(line) {
                return Line::Inlines(kids.from(self.child + 1));
            }
            self.child += 1;
        }
        Line::Other
    }
}
