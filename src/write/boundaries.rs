//! Edges of the spelling selected for a normalized write. A child loss can
//! subsume its parent's loss, so the final diagnostics cannot tell us which
//! fallback was written, or whether a comment opener was escaped.

use super::{grammar, inline, node};
use crate::ast::NodeKind;
use crate::hash::AddrMap;
use crate::view::V;

#[derive(Clone, Copy)]
pub(super) enum Start {
    Empty,
    Blanks,
    LineFeed,
    PaddedLineFeed,
    Comment,
    Other,
}

/// C2-B-130 and C2-B-135 keep leading blanks and literal percent signs
/// throughout a line block, including after an embedded line feed.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Position {
    LineBlock,
    Leading,
    Interior,
    Comment,
}

impl Position {
    pub(super) fn consumes(self, value: &str) -> bool {
        match self {
            Self::Leading => value.starts_with([' ', '\t']),
            Self::Comment => !value.is_empty(),
            Self::Interior | Self::LineBlock => false,
        }
    }

    fn after(self, edge: Boundary, initial: Self) -> Self {
        if self == Self::LineBlock {
            return self;
        }
        if edge.comments(initial).open || (self == Self::Comment && !edge.has_lf) {
            return Self::Comment;
        }
        match edge.transition {
            Transition::Preserve => self,
            Transition::Leading => Self::Leading,
            Transition::Interior => Self::Interior,
        }
    }
}

/// A list may start on a fresh line or just after an inline delimiter.
/// An initial comment can even change which atoms open on later lines.
#[derive(Clone, Copy, Default)]
struct Comments {
    first: bool,
    folded_first: bool,
    open: bool,
}

#[derive(Clone, Copy)]
enum Transition {
    Preserve,
    Leading,
    Interior,
}

#[derive(Clone, Copy)]
pub(super) struct Boundary {
    start: Start,
    transition: Transition,
    has_lf: bool,
    folds_to_blank: bool,
    leading: Comments,
    delimited: Comments,
}

impl Boundary {
    fn of(value: &str) -> Self {
        Self::from_first(value, value.trim_start_matches([' ', '\t']))
    }

    fn from_first(value: &str, first: &str) -> Self {
        let start = if value.is_empty() {
            Start::Empty
        } else if value.starts_with('\n') {
            Start::LineFeed
        } else if first.starts_with('\n') {
            Start::PaddedLineFeed
        } else if first.is_empty() {
            Start::Blanks
        } else {
            Start::Other
        };
        let transition = match first.trim_end_matches([' ', '\t']).as_bytes().last() {
            None => Transition::Preserve,
            Some(b'\n') => Transition::Leading,
            Some(_) => Transition::Interior,
        };
        let has_lf = first.contains('\n');
        Self {
            start,
            transition,
            has_lf,
            folds_to_blank: has_lf && first.trim_start_matches([' ', '\t', '\n']).is_empty(),
            leading: Comments::default(),
            delimited: Comments::default(),
        }
    }

    /// The edge of a mark written as this part and, on a later row, `next`.
    fn joined(self, next: Self) -> Self {
        let comments = |first: Comments, last: Comments| Comments {
            open: last.open,
            ..first
        };
        Self {
            start: self.start,
            transition: match next.transition {
                Transition::Preserve => Transition::Leading,
                transition => transition,
            },
            has_lf: true,
            folds_to_blank: self.folds_to_blank && next.folds_to_blank,
            leading: comments(self.leading, next.leading),
            delimited: comments(self.delimited, next.delimited),
        }
    }

    fn comments(self, initial: Position) -> Comments {
        if initial == Position::Leading {
            self.leading
        } else {
            self.delimited
        }
    }
}

#[derive(Clone, Default)]
pub(super) struct Boundaries(pub(super) AddrMap<usize, Recorded>);

#[derive(Clone, Copy)]
pub(super) enum Recorded {
    Inline(Boundary),
    JoinedCell,
    /// A div written with the hard-break opener.
    HardBreakOpener,
}

/// The ids of one part of a split mark and of the mark.
pub(super) struct MarkPart {
    pub part: usize,
    pub mark: usize,
}

struct Fragment {
    id: usize,
    first: usize,
    folded_first: usize,
    last_line: usize,
    end: usize,
}

/// Offsets into one inline list, discarded as soon as the list is written.
#[derive(Default)]
pub(super) struct Fragments(Vec<Fragment>);

impl Fragments {
    pub(super) fn record(&mut self, edges: &mut Boundaries, n: V<'_>, part: &str, end: usize) {
        let percent = part.contains('%');
        // A later repair may escape a literal opener. Replace the old
        // boundary even when this attempt no longer emits a comment.
        if node::kind(n) != NodeKind::Text || percent {
            let id = node::id(n);
            let first = part.trim_start_matches([' ', '\t']);
            edges
                .0
                .insert(id, Recorded::Inline(Boundary::from_first(part, first)));
            if percent {
                let last = part.rsplit_once('\n').map_or(part, |(_, tail)| tail);
                // Only an opener at the first nonblank or on the final
                // line can change a neighboring field.
                let folded = first.trim_start_matches([' ', '\t', '\n']);
                if folded.starts_with('%') || last.contains('%') {
                    self.0.push(Fragment {
                        id,
                        first: end - first.len(),
                        folded_first: end - folded.len(),
                        last_line: end - last.len(),
                        end,
                    });
                }
            }
        }
    }

    pub(super) fn finish(self, edges: Option<&mut Boundaries>, out: &str, base: usize) {
        if self.0.is_empty() {
            return;
        }
        let Some(edges) = edges else { return };
        let Some(source) = out.get(base..) else {
            return;
        };
        if !source.contains(grammar::LINE_COMMENT) {
            return;
        }
        let mut leading = crate::inline::line_comment_openers(source)
            .into_iter()
            .peekable();
        // Substitute two ordinary bytes to keep the offsets in the delimited
        // interpretation. Without an initial pair both scans are identical.
        let mut delimited = source.strip_prefix(grammar::LINE_COMMENT).map(|rest| {
            crate::inline::line_comment_openers(&format!("xx{rest}"))
                .into_iter()
                .peekable()
        });
        for part in self.0 {
            if let Some(Recorded::Inline(edge)) = edges.0.get_mut(&part.id) {
                edge.leading = part.take_comments(&mut leading);
                edge.delimited = delimited
                    .as_mut()
                    .map_or(edge.leading, |m| part.take_comments(m));
            }
        }
    }
}

impl Fragment {
    fn take_comments(
        &self,
        markers: &mut std::iter::Peekable<impl Iterator<Item = usize>>,
    ) -> Comments {
        let mut comments = Comments::default();
        while let Some(marker) = markers.next_if(|&offset| offset < self.end) {
            comments.first |= marker == self.first;
            comments.folded_first |= marker == self.folded_first;
            comments.open |= marker >= self.last_line;
        }
        comments
    }
}

impl Boundaries {
    pub(super) fn keys(&self) -> impl Iterator<Item = usize> + '_ {
        self.0.keys().copied()
    }

    /// Puts `selected` in place of the entries of `nodes`.
    pub(super) fn replace_below(&mut self, nodes: &[usize], selected: Self) {
        for node in nodes {
            self.0.remove(node);
        }
        self.0.extend(selected.0);
    }

    pub(super) fn record_left_out(&mut self, n: V<'_>) {
        let edge = Recorded::Inline(Boundary::of(""));
        self.0.insert(node::id(n), edge);
    }

    /// Moves each entry to the node that `to` gives. `parts` holds the parts of each split mark in document order.
    pub(super) fn relocate(&mut self, to: impl Fn(usize) -> Option<usize>, parts: &[MarkPart]) {
        let mut marks: AddrMap<usize, Boundary> = AddrMap::default();
        for MarkPart { part, mark } in parts {
            if let Some(Recorded::Inline(edge)) = self.0.remove(part) {
                marks
                    .entry(*mark)
                    .and_modify(|first| *first = first.joined(edge))
                    .or_insert(edge);
            }
        }
        self.0 = self
            .0
            .drain()
            .filter_map(|(id, edge)| Some((to(id)?, edge)))
            .collect();
        let marks = marks.into_iter();
        self.0
            .extend(marks.map(|(mark, edge)| (mark, Recorded::Inline(edge))));
    }

    pub(super) fn mapped(&self, from: V<'_>, to: V<'_>, path: impl Fn(&str) -> String) -> Self {
        let places = node::places(from, &self.keys().collect());
        let mut mapped = Self::default();
        for (id, (at, _)) in places {
            if let Some(n) = node::pointer(to, &path(&at))
                && let Some(&edge) = self.0.get(&id)
            {
                mapped.0.insert(node::id(n), edge);
            }
        }
        mapped
    }

    // Only the space-joined branch of written_cell records a block
    // boundary. A valid continuation row keeps its physical line breaks.
    pub(super) fn record_joined_cell(&mut self, cell: V<'_>) {
        if let Some(block) = node::children(cell).first() {
            self.0.insert(node::id(block), Recorded::JoinedCell);
        }
    }

    pub(super) fn joined_cell(&self, block: V<'_>) -> bool {
        matches!(self.0.get(&node::id(block)), Some(Recorded::JoinedCell))
    }

    pub(super) fn record_hard_break_opener(&mut self, div: V<'_>) {
        self.0.insert(node::id(div), Recorded::HardBreakOpener);
    }

    pub(super) fn has_hard_break_opener(&self, div: V<'_>) -> bool {
        matches!(self.0.get(&node::id(div)), Some(Recorded::HardBreakOpener))
    }

    fn inline(&self, n: V<'_>) -> Option<Boundary> {
        match self.0.get(&node::id(n))? {
            Recorded::Inline(edge) => Some(*edge),
            Recorded::JoinedCell | Recorded::HardBreakOpener => None,
        }
    }

    fn projected(&self, n: V<'_>, folded: bool) -> Option<Boundary> {
        let mut edge = if node::kind(n) == NodeKind::Text {
            let mut edge = Boundary::of(node::text(n));
            if inline::text_suffix(n) {
                edge.transition = Transition::Interior;
                edge.folds_to_blank = false;
            }
            edge
        } else {
            self.inline(n)?
        };
        // C2-L-035: a hard break ends its row of a cell.
        if folded && edge.has_lf && node::kind(n) != NodeKind::HardBreak {
            edge.has_lf = false;
            edge.transition = if edge.folds_to_blank {
                Transition::Preserve
            } else {
                Transition::Interior
            };
        }
        Some(edge)
    }

    pub(super) fn advance(
        &self,
        n: V<'_>,
        position: Position,
        initial: Position,
        folded: bool,
    ) -> Position {
        self.projected(n, folded)
            .map_or(position, |edge| position.after(edge, initial))
    }

    /// Percent signs are literal in a line block (C2-B-135).
    pub(super) fn start_at(&self, n: V<'_>, initial: Position, folded: bool) -> Start {
        if initial == Position::LineBlock {
            self.start(n)
        } else {
            self.comment_start(n, initial, folded)
        }
    }

    pub(super) fn comment_start(&self, n: V<'_>, initial: Position, folded: bool) -> Start {
        if folded
            && self
                .projected(n, folded)
                .is_some_and(|edge| edge.folds_to_blank)
        {
            return Start::Blanks;
        }
        if self.inline(n).is_some_and(|edge| {
            let comments = edge.comments(initial);
            if folded {
                comments.folded_first
            } else {
                comments.first
            }
        }) {
            return Start::Comment;
        }
        self.start(n)
    }

    pub(super) fn start(&self, n: V<'_>) -> Start {
        if node::kind(n) == NodeKind::Text {
            return match Boundary::of(node::text(n)).start {
                Start::Empty | Start::Blanks if inline::text_suffix(n) => Start::Other,
                start => start,
            };
        }
        self.inline(n).map_or(Start::Other, |edge| edge.start)
    }
}
