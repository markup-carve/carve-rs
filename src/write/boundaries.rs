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

    fn after(self, edge: Boundary) -> Self {
        if self == Self::LineBlock {
            return self;
        }
        if edge.comment == Comment::Open
            || (edge.comment == Comment::AtStart && self == Self::Leading)
            || (self == Self::Comment && !edge.has_lf)
        {
            return Self::Comment;
        }
        match edge.transition {
            Transition::Preserve => self,
            Transition::Leading => Self::Leading,
            Transition::Interior => Self::Interior,
        }
    }
}

/// A list can start behind a delimiter. Resolve an initial opener only
/// when the containing line supplies its position (C2-I-023).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Comment {
    None,
    AtStart,
    Open,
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
    comment: Comment,
}

impl Boundary {
    fn of(value: &str) -> Self {
        let start = if value.is_empty() {
            Start::Empty
        } else if value.starts_with('\n') {
            Start::LineFeed
        } else {
            let first = value.trim_start_matches([' ', '\t']);
            if first.is_empty() {
                Start::Blanks
            } else if first.starts_with(grammar::LINE_COMMENT) {
                Start::Comment
            } else {
                Start::Other
            }
        };
        let transition = match value.trim_end_matches([' ', '\t']).as_bytes().last() {
            None => Transition::Preserve,
            Some(b'\n') => Transition::Leading,
            Some(_) => Transition::Interior,
        };
        Self {
            start,
            transition,
            has_lf: value.contains('\n'),
            comment: Comment::None,
        }
    }
}

#[derive(Clone, Default)]
pub(super) struct Boundaries(pub(super) AddrMap<usize, Boundary>);

impl Boundaries {
    pub(super) fn record(&mut self, n: V<'_>, part: &str, previous: Option<char>) {
        // Original pieces of a joined text are considered separately.
        // Keep the latest attempt for literal openers too. A repair can
        // escape one that looked like a comment in the preceding round.
        if node::kind(n) != NodeKind::Text
            || node::text(n)
                .trim_start_matches([' ', '\t'])
                .starts_with(grammar::LINE_COMMENT)
        {
            let mut edge = Boundary::of(part);
            edge.comment = Self::comment_at_end(part, previous);
            self.0.insert(node::id(n), edge);
        }
    }

    fn comment_at_end(part: &str, previous: Option<char>) -> Comment {
        let last = part.rsplit_once('\n').map_or(part, |(_, tail)| tail);
        if !last.contains(grammar::LINE_COMMENT) {
            return Comment::None;
        }
        // A glued initial pair is literal. Scan with a nonspace prefix
        // in that context, since a later pair can still start a comment.
        if part.starts_with(grammar::LINE_COMMENT) && last.len() == part.len() {
            if previous.is_some_and(crate::chars::is_flank_space) {
                return Comment::Open;
            }
            if crate::inline::ends_in_line_comment(&format!("x{part}")) {
                return Comment::Open;
            }
            return if previous.is_none() {
                Comment::AtStart
            } else {
                Comment::None
            };
        }
        if crate::inline::ends_in_line_comment(part) {
            Comment::Open
        } else {
            Comment::None
        }
    }

    pub(super) fn keys(&self) -> impl Iterator<Item = usize> + '_ {
        self.0.keys().copied()
    }

    pub(super) fn relocate(&mut self, to: impl Fn(usize) -> Option<usize>) {
        self.0 = self
            .0
            .drain()
            .filter_map(|(id, edge)| Some((to(id)?, edge)))
            .collect();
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

    pub(super) fn advance(&self, n: V<'_>, position: Position) -> Position {
        if node::kind(n) == NodeKind::Text {
            let mut edge = Boundary::of(node::text(n));
            if inline::text_suffix(n) {
                edge.transition = Transition::Interior;
            }
            return position.after(edge);
        }
        self.0
            .get(&node::id(n))
            .map_or(position, |edge| position.after(*edge))
    }

    pub(super) fn start(&self, n: V<'_>) -> Start {
        if node::kind(n) == NodeKind::Text {
            return match Boundary::of(node::text(n)).start {
                Start::Empty | Start::Blanks if inline::text_suffix(n) => Start::Other,
                Start::Comment => self
                    .0
                    .get(&node::id(n))
                    .map_or(Start::Other, |edge| edge.start),
                start => start,
            };
        }
        self.0
            .get(&node::id(n))
            .map_or(Start::Other, |edge| edge.start)
    }
}
