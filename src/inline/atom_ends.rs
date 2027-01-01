//! Where the atoms of one content that may run over lines end: code spans, braced comments and
//! editorial comments. Built once, so a question costs no search over the rest of the content.
use super::atoms::comment_start;
use super::text_memo::comment_only_starts;
use std::ops::Range;

pub(super) struct AtomEnds {
    percents: Vec<usize>,
    hashes: Vec<usize>,
    /// The length and the start of each run of backticks, sorted.
    ticks: Vec<(usize, usize)>,
    /// The comment-only lines, past which no atom runs (C2-B-138).
    barriers: Vec<usize>,
}

impl AtomEnds {
    pub(super) fn of(text: &str) -> Self {
        let starts = |closer| text.match_indices(closer).map(|(at, _)| at).collect();
        let mut barriers = Vec::new();
        comment_only_starts(text, &mut barriers);
        let mut ticks = Vec::new();
        let mut at = 0;
        while let Some(next) = text.get(at..).and_then(|rest| rest.find('`')) {
            let len = ticks_at(text, at + next);
            ticks.push((len, at + next));
            at += next + len;
        }
        ticks.sort_unstable();
        Self {
            percents: starts("%}"),
            hashes: starts("#}"),
            ticks,
            barriers,
        }
    }

    /// The closer of the atom that is open at the end of `range`, where `comment` is text and any
    /// other line comment is none.
    pub(super) fn running_out(&self, text: &str, range: Range<usize>, comment: &Range<usize>) -> Option<Range<usize>> {
        let mut at = range.start;
        while at < range.end {
            let rest = text.get(at..range.end)?;
            at += rest.find(['`', '{', '\\', '%'])?;
            if let Some(closer) = self.closer(text, at) {
                if closer.end > range.end {
                    return Some(closer);
                }
                at = closer.end;
                continue;
            }
            at += match text.as_bytes().get(at) {
                Some(b'`') => ticks_at(text, at),
                Some(b'\\') => 1 + text.get(at + 1..)?.chars().next()?.len_utf8(),
                Some(b'%') if at >= comment.end && comment_start(text, at) => text.get(at..)?.find('\n')?,
                _ => 1,
            };
        }
        None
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
            let closers = if rest.starts_with("{%") {
                &self.percents
            } else if rest.starts_with("{#") {
                &self.hashes
            } else {
                return None;
            };
            let next = closers.partition_point(|&closer| closer < at + 2);
            let start = *closers.get(next)?;
            start..start + 2
        };
        let barrier = self.barriers.partition_point(|&line| line <= at);
        let is_cut = self.barriers.get(barrier).is_some_and(|&line| line < closer.end);
        (!is_cut).then_some(closer)
    }
}

/// How many backticks stand at `at`.
fn ticks_at(text: &str, at: usize) -> usize {
    let rest = text.as_bytes().get(at..).unwrap_or_default();
    rest.iter().take_while(|&&byte| byte == b'`').count()
}
