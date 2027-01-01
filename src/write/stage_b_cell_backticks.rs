//! C2-W-088: backticks of one table cell that pair with those of the next, although each cell reads back alone.

use super::super::cell_rows::fragment_lines;
use super::super::inline::code_span;
use super::super::node::{N, children, id, kind, s, text};
use super::super::state::Writer;
use crate::ast::NodeKind;
use crate::hash::AddrSet;
use crate::write::grammar::byte;
use std::collections::BTreeMap;
use std::ops::Range;

/// A run of backticks as written: the lengths it offers as a closer, and as an opener.
struct Run<'t> {
    /// The text that holds the run, and its place there. `None` for the runs of a verbatim span.
    text: Option<(N<'t>, Range<usize>)>,
    closes: Vec<usize>,
    opens: Vec<usize>,
}

impl<'t> Run<'t> {
    /// A backslash is content inside a code span, so a closer counts its escaped backtick and an opener does not.
    fn of_text(node: N<'t>, at: Range<usize>, escaped: &[usize]) -> Self {
        let is_escaped = |place: &usize| escaped.binary_search(place).is_ok();
        let starts: Vec<_> = (at.clone())
            .filter(|place| *place == at.start || is_escaped(place))
            .collect();
        let ends = starts.iter().skip(1).copied().chain([at.end]);
        let closes: Vec<_> = starts
            .iter()
            .zip(ends)
            .map(|(from, to)| to - from)
            .collect();
        let opens = (starts.iter().zip(&closes))
            .map(|(start, size)| size - usize::from(is_escaped(start)))
            .collect();
        Self {
            text: Some((node, at)),
            closes,
            opens,
        }
    }
}

/// The runs of one fragment of a cell, and whether a hard break stands before it, so that it starts a line of its own.
#[derive(Default)]
struct Fragment<'t> {
    runs: Vec<Run<'t>>,
    is_broken: bool,
}

/// The runs of a cell by fragment, in the order it is written.
struct CellRuns<'w, 't> {
    w: &'w Writer<'t>,
    fragments: Vec<Fragment<'t>>,
    /// Nothing is written behind the last hard break, so a wrap here is the same line end.
    is_fresh: bool,
}

impl<'t> CellRuns<'_, 't> {
    fn add(&mut self, node: N<'t>, before: Option<N<'t>>) {
        let starts = self.w.wrap_starts.as_ref();
        if starts.is_some_and(|starts| starts.contains(&id(node))) {
            self.wrap();
        }
        match kind(node) {
            NodeKind::HardBreak => self.start(true),
            NodeKind::Text => self.add_text(node),
            NodeKind::Code | NodeKind::Math | NodeKind::LiteralInline | NodeKind::RawInline => {
                let span = code_span(s(node, "value").unwrap_or_default());
                let mut closes: Vec<_> = runs(&span).map(|run| run.len()).collect();
                let first = closes.first().copied().unwrap_or(0);
                closes.extend(self.glued(node, before).map(|size| size + first));
                self.push(Run {
                    text: None,
                    closes,
                    opens: Vec::new(),
                });
            }
            _ => self.is_fresh &= !children(node).is_empty(),
        }
    }

    /// The backticks at the end of the text before `node`, now and with that run escaped: they join its delimiter. A `$`
    /// or `!` stands before the delimiter of math and of a literal.
    fn glued(&self, node: N<'t>, before: Option<N<'t>>) -> impl Iterator<Item = usize> + use<'t> {
        let joins = matches!(kind(node), NodeKind::Code | NodeKind::RawInline);
        let before = before.filter(|before| joins && kind(*before) == NodeKind::Text);
        let last = before.and_then(|before| {
            let value = text(before);
            let run = value.trim_end_matches('`').len()..value.len();
            let escaped = self.w.escapes_of(before);
            (!run.is_empty()).then(|| Run::of_text(before, run, escaped))
        });
        let size = last.map(|run| run.closes.last().copied().unwrap_or(1));
        size.into_iter().flat_map(|size| [1, size])
    }

    fn add_text(&mut self, node: N<'t>) {
        let w = self.w;
        let value = text(node);
        let points = w.wrap_points.as_ref().and_then(|p| p.get(&id(node)));
        let mut points = points.into_iter().flatten().copied().peekable();
        for run in runs(value) {
            while let Some(point) = points.next_if(|point| *point <= run.start) {
                self.wrap_at(point);
            }
            self.push(Run::of_text(node, run, w.escapes_of(node)));
        }
        for point in points.take_while(|point| *point <= value.len()) {
            self.wrap_at(point);
        }
        self.is_fresh &= value.is_empty();
    }

    fn push(&mut self, run: Run<'t>) {
        self.is_fresh = false;
        if let Some(last) = self.fragments.last_mut() {
            last.runs.push(run);
        }
    }

    fn wrap_at(&mut self, point: usize) {
        self.is_fresh &= point == 0;
        self.wrap();
    }

    fn wrap(&mut self) {
        if !self.is_fresh {
            self.start(false);
        }
        self.is_fresh = false;
    }

    fn start(&mut self, is_broken: bool) {
        self.fragments.push(Fragment {
            runs: Vec::new(),
            is_broken,
        });
        self.is_fresh = is_broken;
    }
}

/// The places of the backtick runs of `value`.
fn runs(value: &str) -> impl Iterator<Item = Range<usize>> {
    let bytes = value.as_bytes();
    let is_tick = |byte: &u8| *byte == byte::TICK;
    let mut from = 0;
    std::iter::from_fn(move || {
        let start = from + bytes.get(from..)?.iter().position(is_tick)?;
        let rest = bytes.get(start..)?.iter();
        from = start + rest.take_while(|byte| is_tick(byte)).count();
        Some(start..from)
    })
}

fn cell_fragments<'t>(w: &Writer<'t>, cell: N<'t>) -> Vec<Fragment<'t>> {
    let mut runs = CellRuns {
        w,
        fragments: vec![Fragment::default()],
        is_fresh: false,
    };
    let mut pending = vec![(cell, None)];
    while let Some((node, before)) = pending.pop() {
        runs.add(node, before);
        let inside = children(node);
        let before = |at: usize| at.checked_sub(1).and_then(|at| inside.get(at));
        let inside = inside.iter().enumerate().rev();
        pending.extend(inside.map(|(at, node)| (node, before(at))));
    }
    // A hard break at the end of a cell writes no line.
    if runs.is_fresh {
        runs.fragments.pop();
    }
    runs.fragments
}

/// The runs of `row` by the line they are written on. Without a record that fits, a cell breaks only behind a hard break
/// (C2-L-035).
fn row_runs<'t>(w: &Writer<'t>, row: N<'t>) -> BTreeMap<usize, Vec<Run<'t>>> {
    let mut lines: BTreeMap<usize, Vec<Run<'t>>> = BTreeMap::new();
    for cell in children(row) {
        let fragments = cell_fragments(w, cell);
        let recorded = fragment_lines(w, row, cell, fragments.len());
        let mut line = 0;
        for (at, fragment) in fragments.into_iter().enumerate() {
            line = match &recorded {
                Some(places) => places.get(at).copied().unwrap_or(line),
                None => line + usize::from(fragment.is_broken),
            };
            lines.entry(line).or_default().extend(fragment.runs);
        }
    }
    lines
}

/// The backticks of `row` that stand in a run which a later run of its line would close, in its cell or a later one: a
/// code span holds the pipe between them (C2-B-169). Every backtick of such a run is escaped, so it closes only one.
pub(super) fn paired_backticks<'t>(w: &Writer<'t>, row: N<'t>) -> Vec<(N<'t>, usize)> {
    let mut paired = Vec::new();
    for runs in row_runs(w, row).into_values() {
        let mut closers = AddrSet::default();
        for run in runs.into_iter().rev() {
            let is_closed = run.opens.iter().any(|size| closers.contains(size));
            if let Some((node, at)) = run.text.filter(|_| is_closed) {
                closers.insert(1);
                paired.extend(at.map(|at| (node, at)));
            } else {
                closers.extend(run.closes);
            }
        }
    }
    paired
}
