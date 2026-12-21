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

#[derive(Clone, Copy)]
pub(super) struct Boundary {
    start: Start,
    // None means the spelling leaves the previous line-start state intact.
    line_start: Option<bool>,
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
        let line_start = value
            .trim_end_matches([' ', '\t'])
            .as_bytes()
            .last()
            .map(|b| *b == b'\n');
        Self { start, line_start }
    }
}

#[derive(Clone, Default)]
pub(super) struct Boundaries(pub(super) AddrMap<usize, Boundary>);

impl Boundaries {
    pub(super) fn record(&mut self, n: V<'_>, part: &str) {
        // Original pieces of a joined text are considered separately.
        // Keep the latest attempt for literal openers too. A repair can
        // escape one that looked like a comment in the preceding round.
        if node::kind(n) != NodeKind::Text
            || node::text(n)
                .trim_start_matches([' ', '\t'])
                .starts_with(grammar::LINE_COMMENT)
        {
            self.0.insert(node::id(n), Boundary::of(part));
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

    pub(super) fn starts_line_after(&self, n: V<'_>, leading: bool) -> bool {
        if node::kind(n) == NodeKind::Text {
            return !inline::text_suffix(n)
                && Boundary::of(node::text(n)).line_start.unwrap_or(leading);
        }
        self.0
            .get(&node::id(n))
            .is_some_and(|edge| edge.line_start.unwrap_or(leading))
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
