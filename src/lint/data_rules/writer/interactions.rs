//! A later escape can hide an autolink or a braced pair that appeared
//! when an earlier request broke a literal attribute (C2-W-146).
use super::{Round, Schedule, SourceOffset, attributes};
use crate::hash::AddrSet;
use std::ops::Range;

pub(crate) struct Interactions<'a> {
    pub source: &'a str,
    pub offsets: &'a Schedule,
    pub pairs: &'a Schedule,
}

impl Interactions<'_> {
    pub fn limit(
        &self,
        writable: &AddrSet<SourceOffset>,
        contents: &[Range<usize>],
    ) -> Option<Round> {
        let last = self.pairs.values().copied().max().unwrap_or(Round(0));
        let mut exposures = Vec::new();
        let mut limit = None;
        for (start, attribute) in attributes(self.source, writable) {
            self.attribute(attribute, start, &mut exposures, &mut limit);
        }
        exposures.retain(|&(_, r)| r < last && limit.is_none_or(|stop| r < stop));
        if exposures.is_empty() {
            return limit;
        }
        exposures.sort_unstable();
        for content in contents {
            let from = exposures.partition_point(|(at, _)| *at < content.start);
            let end = exposures.partition_point(|(at, _)| *at < content.end);
            if from < end
                && let Some(events) = exposures.get(from..end)
            {
                self.check_content(content, events, &mut limit);
            }
        }
        limit
    }

    fn escape(&self, pos: usize) -> Option<Round> {
        let at = SourceOffset(pos);
        self.offsets
            .get(&at)
            .into_iter()
            .chain(self.pairs.get(&at))
            .copied()
            .min()
    }

    // A nested suffix can remain intact after an outer value fails.
    // Walking inside out gives each segment the earliest escape in
    // its innermost protecting attribute, including the opening brace.
    fn attribute(
        &self,
        text: &str,
        start: usize,
        exposures: &mut Vec<(usize, Round)>,
        limit: &mut Option<Round>,
    ) {
        let mut first = Round(usize::MAX);
        let mut end = text.len();
        for from in crate::lint::data_attrs::suffix::starts(text)
            .into_iter()
            .rev()
        {
            let mut last_link = Round(0);
            let mut delimiter = false;
            for i in from..end {
                let b = text.as_bytes().get(i);
                if matches!(b, Some(b'{' | b'}')) {
                    delimiter |= braced_mark(text, i);
                }
                if let Some(round) = self.escape(start + i) {
                    first = first.min(round);
                    if b == Some(&b'<') && crate::inline::angle(text, i).is_some() {
                        last_link = last_link.max(round);
                    }
                }
            }
            if first < last_link {
                *limit = Some(first.min(limit.unwrap_or(first)));
            }
            if delimiter && first.0 != usize::MAX {
                exposures.push((start + from, first));
            }
            end = from;
        }
    }

    // A block group can contain several independent delimiter stacks.
    // Use one complete inline content, including code between text runs
    // and literal closers beyond the last attribute. All its positions
    // must reflect the same round, even those exposed in an earlier one.
    fn check_content(
        &self,
        content: &Range<usize>,
        events: &[(usize, Round)],
        limit: &mut Option<Round>,
    ) {
        let Some(raw) = self.source.get(content.clone()) else {
            return;
        };
        let mut rounds: Vec<_> = events.iter().map(|&(_, r)| r).collect();
        rounds.sort_unstable();
        rounds.dedup();
        for round in rounds {
            if limit.is_some_and(|stop| stop <= round) {
                break;
            }
            if self.hides_pair(raw, content.start, round) {
                *limit = Some(round);
                break;
            }
        }
    }

    fn hides_pair(&self, raw: &str, start: usize, round: Round) -> bool {
        let mut spelling = String::with_capacity(raw.len());
        let mut later = AddrSet::default();
        for (i, ch) in raw.char_indices() {
            if let Some(escape) = self.escape(start + i) {
                if escape <= round {
                    spelling.push('\\');
                } else if crate::tables::BRACED_MARKS.contains(ch) {
                    later.insert(spelling.len());
                }
            }
            spelling.push(ch);
        }
        let mut hidden = false;
        if !later.is_empty() {
            crate::inline::braced_pairs(&spelling, |open, close| {
                hidden |= later.contains(&open) || later.contains(&close);
            });
        }
        hidden
    }
}

fn braced_mark(text: &str, i: usize) -> bool {
    let bytes = text.as_bytes();
    let mark = if bytes.get(i) == Some(&b'{') {
        bytes.get(i + 1)
    } else {
        i.checked_sub(1).and_then(|at| bytes.get(at))
    };
    mark.is_some_and(|b| crate::tables::BRACED_MARKS.as_bytes().contains(b))
}
