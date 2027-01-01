//! Where the atoms of one content that may run over lines end: code spans, braced comments and
//! editorial comments. Built once, so a question costs no search over the rest of the content.
use super::atoms::comment_start;
use super::label_comments::closers;
use super::text_memo::comment_only_starts;
use crate::chars::is_joining;
use crate::pair_marks::escaped;
use std::ops::Range;

pub(super) struct AtomEnds {
    percents: Vec<usize>,
    hashes: Vec<usize>,
    /// The `]` that no backslash escapes, and such `[`.
    brackets: Vec<usize>,
    openers: Vec<usize>,
    /// The length and the start of each run of backticks, sorted.
    ticks: Vec<(usize, usize)>,
    /// The first `%%` of each line that may start a comment.
    comments: Vec<usize>,
    /// The comment-only lines, past which no atom runs (C2-B-138).
    barriers: Vec<usize>,
}

impl AtomEnds {
    pub(super) fn of(text: &str) -> Self {
        let starts = |closer| text.match_indices(closer).map(|(at, _)| at).collect();
        let mut barriers = Vec::new();
        comment_only_starts(text, &mut barriers);
        Self {
            percents: starts("%}"),
            hashes: starts("#}"),
            brackets: closers(text).collect(),
            openers: text.match_indices('[').map(|(at, _)| at).filter(|&at| !escaped(text, at)).collect(),
            ticks: tick_runs(text),
            comments: line_comments(text),
            barriers,
        }
    }

    /// The closer of the atom or the label that starts at `at`. The line comment at `comment` is text,
    /// so its line ends no atom.
    pub(super) fn closer(&self, text: &str, at: usize, comment: usize) -> Option<Range<usize>> {
        let rest = text.get(at..)?;
        if rest.starts_with(['[', '^']) {
            return self.label_closer(at);
        }
        let closer = if rest.starts_with('`') {
            let len = ticks_at(text, at);
            let next = self.ticks.partition_point(|&run| run < (len, at + len));
            let run = self.ticks.get(next).filter(|run| run.0 == len)?;
            run.1..run.1 + len
        } else {
            self.braced_closer(rest, at)?
        };
        let barrier = self.barriers.partition_point(|&line| line <= at);
        let mut below = self.barriers.iter().skip(barrier).filter(|&&line| line != comment);
        let is_cut = below.next().is_some_and(|&line| line < closer.end);
        (!is_cut).then_some(closer)
    }

    /// The first of the ascending `openers` whose atom runs over the comment-only line at `comment` once
    /// that is text.
    pub(super) fn first_over(&self, text: &str, openers: &[usize], comment: usize) -> Option<usize> {
        let line = self.barriers.binary_search(&comment).ok()?;
        let barrier = line.checked_sub(1).and_then(|last| self.barriers.get(last));
        let near = openers.partition_point(|&opener| Some(&opener) < barrier);
        let mut above = openers.iter().skip(near).copied().take_while(|&opener| opener < comment);
        above.find(|&opener| {
            let closer = self.closer(text, opener, comment);
            closer.is_some_and(|closer| closer.start > comment)
        })
    }

    /// The next `]` from `at` on.
    pub(super) fn bracket(&self, at: usize) -> Option<usize> {
        let next = self.brackets.partition_point(|&bracket| bracket < at);
        self.brackets.get(next).copied()
    }

    /// The `[` in front of `at` with no `]` between: a label may open at each.
    pub(super) fn open_brackets(&self, at: usize) -> &[usize] {
        let closer = self.brackets.partition_point(|&bracket| bracket < at);
        let last = closer.checked_sub(1).and_then(|last| self.brackets.get(last));
        let from = self.openers.partition_point(|opener| Some(opener) < last);
        let to = self.openers.partition_point(|&opener| opener < at);
        self.openers.get(from..to).unwrap_or(&[])
    }

    /// The `]` of the label that opens at `at`, unless a line comment starts in front (C2-I-077).
    fn label_closer(&self, at: usize) -> Option<Range<usize>> {
        let closer = self.bracket(at + 1)?;
        let comment = self.comments.partition_point(|&comment| comment <= at);
        let is_cut = self.comments.get(comment).is_some_and(|&comment| comment < closer);
        (!is_cut).then_some(closer..closer + 1)
    }

    /// The closer of the `{%` or `{#` that `rest` starts with, at `at`.
    fn braced_closer(&self, rest: &str, at: usize) -> Option<Range<usize>> {
        let (closers, content) = match rest.strip_prefix("{%") {
            Some(content) => (&self.percents, content),
            None => (&self.hashes, rest.strip_prefix("{#")?),
        };
        // `{##}` is empty, so it is no editorial comment.
        if content.starts_with(is_joining) || rest.starts_with("{##}") {
            return None;
        }
        let next = closers.partition_point(|&closer| closer < at + 2);
        closers.get(next).map(|&start| start..start + 2)
    }
}

fn tick_runs(text: &str) -> Vec<(usize, usize)> {
    let mut runs = Vec::new();
    let mut at = 0;
    while let Some(next) = text.get(at..).and_then(|rest| rest.find('`')) {
        let len = ticks_at(text, at + next);
        runs.push((len, at + next));
        at += next + len;
    }
    runs.sort_unstable();
    runs
}

fn line_comments(text: &str) -> Vec<usize> {
    let mut at = 0;
    let lines = text.split_inclusive('\n').filter_map(|line| {
        let start = at;
        at += line.len();
        let mut signs = line.match_indices("%%").map(|(sign, _)| start + sign);
        signs.find(|&sign| comment_start(text, sign))
    });
    lines.collect()
}

/// How many backticks stand at `at`.
fn ticks_at(text: &str, at: usize) -> usize {
    let rest = text.as_bytes().get(at..).unwrap_or_default();
    rest.iter().take_while(|&&byte| byte == b'`').count()
}
