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
    folds_to_blank: bool,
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
            } else {
                Start::Other
            }
        };
        let transition = match value.trim_end_matches([' ', '\t']).as_bytes().last() {
            None => Transition::Preserve,
            Some(b'\n') => Transition::Leading,
            Some(_) => Transition::Interior,
        };
        let has_lf = value.contains('\n');
        Self {
            start,
            transition,
            has_lf,
            folds_to_blank: has_lf && value.trim_matches([' ', '\t', '\n']).is_empty(),
            comment: Comment::None,
        }
    }
}

#[derive(Clone, Default)]
pub(super) struct Boundaries(pub(super) AddrMap<usize, Boundary>);

struct Fragment {
    id: usize,
    first: usize,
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
            edges.0.insert(id, Boundary::of(part));
            if percent {
                let first = part.trim_start_matches([' ', '\t']);
                let last = part.rsplit_once('\n').map_or(part, |(_, tail)| tail);
                // Only an opener at the first nonblank or on the final
                // line can change a neighboring field.
                if first.starts_with('%') || last.contains('%') {
                    self.0.push(Fragment {
                        id,
                        first: end - first.len(),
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
        let mut fragments = self.0.into_iter().peekable();
        for marker in comment_openers(source) {
            while fragments.peek().is_some_and(|part| part.end <= marker) {
                fragments.next();
            }
            if let Some(part) = fragments.peek()
                && let Some(edge) = edges.0.get_mut(&part.id)
            {
                part.mark(edge, marker);
            }
        }
    }
}

// A list behind a delimiter treats an initial %% as text. Retain the
// conditional opener at zero and find later ones in that literal context.
fn comment_openers(source: &str) -> Vec<usize> {
    let Some(rest) = source.strip_prefix(grammar::LINE_COMMENT) else {
        return crate::inline::line_comment_openers(source);
    };
    let mut markers = crate::inline::line_comment_openers(&format!("xx{rest}"));
    markers.insert(0, 0);
    markers
}

impl Fragment {
    fn mark(&self, edge: &mut Boundary, marker: usize) {
        if marker == self.first {
            edge.start = Start::Comment;
        }
        if marker >= self.last_line {
            edge.comment = if marker == 0 {
                Comment::AtStart
            } else {
                Comment::Open
            };
        }
    }
}

impl Boundaries {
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

    // Only the space-joined branch of written_cell records a block
    // boundary. A valid continuation row keeps its physical line breaks.
    pub(super) fn record_joined_cell(&mut self, cell: V<'_>, joined: &str) {
        if let Some(block) = node::children(cell).first() {
            self.0.insert(node::id(block), Boundary::of(joined));
        }
    }

    pub(super) fn joined_cell(&self, block: V<'_>) -> bool {
        self.0.contains_key(&node::id(block))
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
            *self.0.get(&node::id(n))?
        };
        if folded && edge.has_lf {
            edge.has_lf = false;
            edge.transition = if edge.folds_to_blank {
                Transition::Preserve
            } else {
                Transition::Interior
            };
        }
        Some(edge)
    }

    pub(super) fn advance(&self, n: V<'_>, position: Position, folded: bool) -> Position {
        self.projected(n, folded)
            .map_or(position, |edge| position.after(edge))
    }

    pub(super) fn comment_start(&self, n: V<'_>, folded: bool) -> Start {
        if folded
            && self
                .projected(n, folded)
                .is_some_and(|edge| edge.folds_to_blank)
        {
            return Start::Blanks;
        }
        self.start(n)
    }

    pub(super) fn start(&self, n: V<'_>) -> Start {
        if node::kind(n) == NodeKind::Text {
            return match Boundary::of(node::text(n)).start {
                Start::Empty | Start::Blanks if inline::text_suffix(n) => Start::Other,
                Start::Other
                    if node::text(n)
                        .trim_start_matches([' ', '\t'])
                        .starts_with('%') =>
                {
                    self.0
                        .get(&node::id(n))
                        .map_or(Start::Other, |edge| edge.start)
                }
                start => start,
            };
        }
        self.0
            .get(&node::id(n))
            .map_or(Start::Other, |edge| edge.start)
    }
}
