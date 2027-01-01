//! Where the atoms of one content that may run over lines end: code spans, braced comments and
//! editorial comments. Built once, so a question costs no search over the rest of the content.
use super::atoms::comment_start;
use super::text_memo::comment_only_starts;
use crate::attr::BlockMemo;
use crate::chars::is_joining;
use std::ops::Range;

pub(super) struct AtomEnds {
    percents: Vec<usize>,
    hashes: Vec<usize>,
    /// The length and the start of each run of backticks, sorted.
    ticks: Vec<(usize, usize)>,
    /// From the first `%%` of a line that may start a comment to the end of the line.
    comments: Vec<Range<usize>>,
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
            ticks: tick_runs(text),
            comments: line_comments(text),
            barriers,
        }
    }

    /// Whether `at` stands in a line comment when no atom and no image holds the `%%`.
    pub(super) fn in_comment(&self, at: usize) -> bool {
        self.comment_end(at).is_some()
    }

    fn comment_end(&self, at: usize) -> Option<usize> {
        let next = self.comments.partition_point(|comment| comment.end <= at);
        self.comments.get(next).filter(|comment| comment.start <= at).map(|comment| comment.end)
    }

    /// The closer of the atom that is open at the end of `range`, which starts at `comment`. That one
    /// is text; another line comment is text while an image opener in front is open (C2-I-074).
    pub(super) fn running_out(&self, text: &str, range: Range<usize>, comment: &Range<usize>) -> Option<Range<usize>> {
        let text_to_end = text.get(..range.end)?;
        let mut blocks = BlockMemo::default();
        // The open brackets from the first image opener on.
        let mut in_image = 0_usize;
        let mut at = range.start;
        while let Some(next) = text_to_end.get(at..).and_then(|rest| rest.find(['`', '{', '\\', '%', '[', ']'])) {
            at += next;
            let is_brace = text.as_bytes().get(at) == Some(&b'{');
            if let Some((_, end)) = is_brace.then(|| blocks.parse(text_to_end, at)).flatten() {
                at = end;
            } else if let Some(closer) = self.closer(text, at) {
                if closer.end > range.end {
                    return Some(closer);
                }
                at = closer.end;
            } else {
                at = self.past_sign(text, at, at >= comment.end, &mut in_image)?;
            }
        }
        None
    }

    /// The offset behind the sign at `at`, which starts no atom, and behind the line comment it starts
    /// where one `may_start`. Counts the brackets open `in_image`.
    fn past_sign(&self, text: &str, at: usize, may_start: bool, in_image: &mut usize) -> Option<usize> {
        match text.as_bytes().get(at)? {
            b'`' => return Some(at + ticks_at(text, at)),
            b'\\' => return Some(at + 1 + text.get(at + 1..)?.chars().next()?.len_utf8()),
            b'%' if may_start && *in_image == 0 => return self.comment_end(at).or(Some(at + 1)),
            b'[' if *in_image > 0 || text.get(..at)?.ends_with('!') => *in_image += 1,
            b']' => *in_image = in_image.saturating_sub(1),
            _ => {}
        }
        Some(at + 1)
    }

    /// The closer of the atom that starts at `at`.
    fn closer(&self, text: &str, at: usize) -> Option<Range<usize>> {
        let rest = text.get(at..)?;
        let closer = if rest.starts_with('`') {
            let len = ticks_at(text, at);
            let next = self.ticks.partition_point(|&run| run < (len, at + len));
            let run = self.ticks.get(next).filter(|run| run.0 == len)?;
            run.1..run.1 + len
        } else {
            self.braced_closer(rest, at)?
        };
        let barrier = self.barriers.partition_point(|&line| line <= at);
        let is_cut = self.barriers.get(barrier).is_some_and(|&line| line < closer.end);
        (!is_cut).then_some(closer)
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

fn line_comments(text: &str) -> Vec<Range<usize>> {
    let mut at = 0;
    let lines = text.split_inclusive('\n').filter_map(|line| {
        let start = at;
        at += line.len();
        let mut signs = line.match_indices("%%").map(|(sign, _)| start + sign);
        let first = signs.find(|&sign| comment_start(text, sign))?;
        Some(first..start + line.trim_end_matches('\n').len())
    });
    lines.collect()
}

/// How many backticks stand at `at`.
fn ticks_at(text: &str, at: usize) -> usize {
    let rest = text.as_bytes().get(at..).unwrap_or_default();
    rest.iter().take_while(|&&byte| byte == b'`').count()
}
